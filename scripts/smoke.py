"""Exercise the real HTTP entry point and the constrained adapter, no external traffic."""
import json, os, socket, subprocess, sys, threading, time, urllib.error, urllib.request
from http.server import BaseHTTPRequestHandler, HTTPServer
from pathlib import Path
from contextlib import contextmanager

bin = str(Path(sys.argv[1] if len(sys.argv)>1 else "target/debug/findoc").resolve())
def fetch(url, payload=None):
    req=urllib.request.Request(url, data=None if payload is None else json.dumps(payload).encode(),
        headers={"Content-Type":"application/json"})
    with urllib.request.urlopen(req,timeout=4) as r: return r.read()
@contextmanager
def app(extra):
    with socket.socket() as s:
        s.bind(("127.0.0.1",0)); port=s.getsockname()[1]
    url=f"http://127.0.0.1:{port}"
    env={k:v for k,v in os.environ.items() if not k.startswith("FINDOC_")}
    p=subprocess.Popen([bin,"serve"],env={**env,"FINDOC_BIND":f"127.0.0.1:{port}",**extra},stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
    try:
        for i in range(100):
            if p.poll() is not None: raise RuntimeError("service exited")
            try: fetch(url+"/health"); break
            except OSError: time.sleep(.04)
        else: raise RuntimeError("server did not start")
        yield url
    finally:
        p.terminate();p.wait(timeout=5)
def ask(url,q):
    return json.loads(fetch(url+"/api/ask",{"question":q}))
with app({}) as url:
    assert b"Show me the source" in fetch(url)
    assert len(json.loads(fetch(url+"/api/filings")))==24
    a=ask(url,"What was Aster Quay's revenue in FY2025?")
    assert a["answer"]=="USD 158 million" and a["mode"]=="extractive-baseline"
    c=a["citations"][0]
    assert fetch(url+"/docs/"+c["doc"]).decode().splitlines()[c["line"]-1]=="- "+c["quote"]
    assert ask(url,"Brindle Loom cash from operations 2025")["reason"]=="conflicting_current_sources"
    assert ask(url,"Brindle Loom revenue in Latvia 2024")["status"]=="abstained"
    for payload,code in [({"wrong":"value"},400),({"question":"a"*9000},413)]:
        try: fetch(url+"/api/ask",payload)
        except urllib.error.HTTPError as e: assert e.code==code
        else: raise AssertionError("invalid input accepted")
class Stub(BaseHTTPRequestHandler):
    prediction=None
    def do_POST(self):
        assert self.path=="/v1/chat/completions"
        payload=json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        assert payload["model"]=="local-stub" and "USD 158 million" in payload["messages"][1]["content"]
        response=json.dumps({"choices":[{"message":{"content":self.prediction}}]}).encode()
        self.send_response(200);self.send_header("Content-Length",str(len(response)));self.end_headers();self.wfile.write(response)
    def log_message(self,*args): pass
with HTTPServer(("127.0.0.1",0),Stub) as stub:
    thread=threading.Thread(target=stub.serve_forever,daemon=True);thread.start()
    try:
        with app({"FINDOC_MODE":"llm","FINDOC_MODEL":"local-stub","FINDOC_ENDPOINT":f"http://127.0.0.1:{stub.server_port}/v1/chat/completions"}) as url:
            Stub.prediction='{"source":0,"answer":"USD 158 million"}'
            assert ask(url,"Aster Quay 2025 revenue")["answer"]=="USD 158 million"
            Stub.prediction='{"source":0,"answer":"USD 999 million"}'
            assert ask(url,"Aster Quay 2025 revenue")["reason"]=="model_did_not_return_supported_evidence"
    finally: stub.shutdown()
print("PASS: live HTTP baseline, source links, errors, model-adapter stub accept/reject")
