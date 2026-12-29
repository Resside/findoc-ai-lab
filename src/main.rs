mod answer;
mod bench;
mod index;
mod model;
use serde::Deserialize;
use serde_json::json;
use std::{io::Read, path::Path};
use tiny_http::{Header, Method, Request, Response, Server};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;
const WEB: &str = include_str!("../web/index.html");
fn reply(r: Request, code: u16, mime: &str, data: String) {
    let h = |k: &str, v: &str| Header::from_bytes(k.as_bytes(), v.as_bytes()).unwrap();
    let _=r.respond(Response::from_string(data).with_status_code(code).with_header(h("Content-Type",mime)).with_header(h("Cache-Control","no-store")).with_header(h("X-Content-Type-Options","nosniff")).with_header(h("Content-Security-Policy","default-src 'none'; script-src 'self' 'unsafe-inline'; style-src 'self' 'unsafe-inline'; connect-src 'self'; base-uri 'none'; frame-ancestors 'none'")));
}
fn serve(idx: &index::Index, provider: Option<&model::Provider>) -> Result<()> {
    let addr = std::env::var("FINDOC_BIND").unwrap_or_else(|_| "127.0.0.1:8080".into());
    let server = Server::http(&addr)?;
    eprintln!("FinDoc listening at http://{addr}");
    for mut req in server.incoming_requests() {
        let path = req.url().split('?').next().unwrap_or("").to_owned();
        const JSON: &str = "application/json; charset=utf-8";
        match (req.method(),path.as_str()){
            (&Method::Get,"/")=>reply(req,200,"text/html; charset=utf-8",WEB.into()),
            (&Method::Get,"/health")=>reply(req,200,JSON,json!({"ok":true,"mode":if provider.is_some(){"grounded-llm"}else{"extractive-baseline"}}).to_string()),
            (&Method::Get,"/api/filings")=>reply(req,200,JSON,serde_json::to_string(&idx.manifest()?)?),
            (&Method::Get,p) if p.starts_with("/docs/")=>{let src=idx.document(&p[6..])?;reply(req,if src.is_some(){200}else{404},"text/plain; charset=utf-8",src.unwrap_or_else(||"Filing not found".into()))},
            (&Method::Post,"/api/ask")=>{
                #[derive(Deserialize)]struct Input{question:String}
                let mut buf=Vec::new();let read=req.as_reader().take(8193).read_to_end(&mut buf);
                if read.is_err()||buf.len()>8192{reply(req,413,JSON,json!({"error":"request too large"}).to_string());continue}
                let q=match serde_json::from_slice::<Input>(&buf){Ok(r) if !r.question.trim().is_empty() && r.question.len()<=1000=>r.question,_=>{reply(req,400,JSON,json!({"error":"expected JSON with a question of 1–1000 bytes"}).to_string());continue}};
                match answer::ask(idx,&q,provider){Ok(a)=>reply(req,200,JSON,serde_json::to_string(&a)?),Err(_)=>reply(req,502,JSON,json!({"error":"inference or retrieval failed; check the configured endpoint"}).to_string())}
            },
            _=>reply(req,404,JSON,json!({"error":"not found"}).to_string())
        }
    }
    Ok(())
}
fn run() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("findoc [serve | ask QUESTION | bench | filings]\nDefault mode: extractive baseline. Set FINDOC_MODE=llm for constrained local generation.");
        return Ok(());
    }
    let data = std::env::var("FINDOC_DOCS").unwrap_or_else(|_| "data/documents".into());
    let idx = index::Index::load(Path::new(&data))?;
    let provider = match std::env::var("FINDOC_MODE")
        .unwrap_or_else(|_| "baseline".into())
        .as_str()
    {
        "llm" => Some(model::Provider::from_env()?),
        "baseline" => None,
        _ => return Err("unknown FINDOC_MODE; use baseline or llm".into()),
    };
    let p = provider.as_ref();
    match args.first().map(String::as_str).unwrap_or("serve") {
        "serve" => serve(&idx, p)?,
        "ask" if args.len() > 1 => println!(
            "{}",
            serde_json::to_string_pretty(&answer::ask(&idx, &args[1..].join(" "), p)?)?
        ),
        "bench" => println!(
            "{}",
            serde_json::to_string_pretty(&bench::run(
                &idx,
                Path::new("data/eval/questions.jsonl"),
                p
            )?)?
        ),
        "filings" => println!("{}", serde_json::to_string_pretty(&idx.manifest()?)?),
        _ => return Err("expected: serve | ask QUESTION | bench | filings".into()),
    }
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("FinDoc: {e}");
        std::process::exit(1)
    }
}
#[cfg(test)]
mod tests;
