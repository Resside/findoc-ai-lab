# What the model added — and what it broke

**Question.** When a number already has an unambiguous source, does introducing a small local language model help? This deliberately narrow setup makes that comparison measurable. All modes share the same retrieval logic, conflict gate, corpus and 106 questions. Only the generation/validation stage changes.

| Mode | Responses on 84 answerable | Validation rejections | Overall correct | Citation precision | Correct required refusals | p50 / p95 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| [Deterministic extractor](../reports/baseline.json) | 84/84 | 0 | 106/106 | 84/84 | 22/22 | 0.043 / 0.088 ms |
| [SmolLM2, JSON object, strict value](../reports/smollm2-json.json) | 0/84 | 84 | 22/106 | undefined (no citations) | 22/22 | 343 / 430 ms |
| [SmolLM2, JSON Schema, strict value](../reports/smollm2-schema.json) | 0/84 | 84 | 22/106 | undefined (no citations) | 22/22 | 193 / 268 ms |
| [SmolLM2, JSON Schema, punctuation-normalized](../reports/smollm2-schema-normalized.json) | 65/84 | 19 | 87/106 | 65/65 | 22/22 | 183 / 284 ms |

**Takeaway:** for this structured corpus, ship the **extractor by default**. It is cheaper to operate and more useful. The best tested model mode answered 61.3% of all 106 cases (77.4% of answerable cases), versus 79.2% (100% of answerable cases) for the extractor. It produced no accepted wrong value in these fixtures, but its extra refusals are costly. High abstention recall alone hides this difference.

### Why the strict check failed

On the demo question, plain JSON mode echoed the input object rather than selecting a fact. The schema-constrained model returned `{"answer":"USD 158 million.","source":0}`: the correct figure, but with the filing's sentence-ending period. Both were rejected by strict validation.

After inspecting that example we changed **one** rule: ignore outer whitespace and one terminal period; never change digits, units, currency or source identity. The JSON schema only constrains field names and types. It never contains the gold answer or an enumeration of valid values. The supported response is always taken from the cited filing. Negative tests reject changed currency, magnitude, decimals and appended prose.

This is an **iterated development fixture**, not held-out validation: the observed failure informed the normalization change. Do not compare these results to general LLM benchmarks or claim robustness on real financial reports.

### Reproduce the local CPU run

Tested on Linux x86-64, Rust 1.89.0 release build, SQLite bundled by rusqlite. Model: [Hugging Face SmolLM2-135M-Instruct](https://huggingface.co/HuggingFaceTB/SmolLM2-135M-Instruct); [bartowski GGUF quantization](https://huggingface.co/bartowski/SmolLM2-135M-Instruct-GGUF/tree/09816acd5d99df7be770d85ea30822623dab342c), Q4_K_M. Both model cards declare Apache-2.0. No weights or engine binaries are distributed in this project. Engine: [llama.cpp b6760](https://github.com/ggml-org/llama.cpp/releases/tag/b6760), Linux x64 build, 3 CPU threads, 1024 context, temperature 0, up to 96 response tokens, one slot. No external inference, API fees or billing telemetry.

1. Obtain the engine and `SmolLM2-135M-Instruct-Q4_K_M.gguf` from the exact published links above. The GGUF SHA-256 from this run was `2e8040ceae7815abe0dcb3540b9995eaa1fa0d2ca9e797d0a635ae4433c68c2d`. Do not send private documents to an external provider.
2. Start the engine in one terminal (adapt paths for your installation):

```sh
llama-server -m /path/to/SmolLM2-135M-Instruct-Q4_K_M.gguf --host 127.0.0.1 --port 8092 -c 1024 -t 3 --alias smollm2-135m-instruct-q4_k_m
```

3. In a separate terminal, from the project root (POSIX shell):

```sh
cargo build --locked --release
target/release/findoc bench
export FINDOC_MODE=llm FINDOC_MODEL=smollm2-135m-instruct-q4_k_m
export FINDOC_ENDPOINT=http://127.0.0.1:8092/v1/chat/completions
FINDOC_FORMAT=json   FINDOC_VALUE_MATCH=strict      target/release/findoc bench
FINDOC_FORMAT=schema FINDOC_VALUE_MATCH=strict      target/release/findoc bench
FINDOC_FORMAT=schema FINDOC_VALUE_MATCH=punctuation target/release/findoc bench
```

Runtime reads the model name only for provider routing. No answer lookup uses a question ID or the gold file. The 22 unsupported/conflicting cases were decided **before** sending anything to the model; each model evaluation made 84 real inference calls. Each report lists individual failures. Latencies are one run on a shared machine and include pre-model refusals. They are **not** guarantees for other CPUs, models, model servers or provider APIs.

### Checks and limits

* 11 Rust tests; source-line traceability, stale revisions, conflict detection, missing metrics, unknown qualifiers, typed units, untrusted editorial note, malformed model output and narrow normalization all covered.
* Rustfmt and Clippy (warnings denied); live HTTP and local mock-provider contract smoke tests; local **real** model benchmark as above.
* Chromium desktop (1100×850) and mobile (390×844) widths: submit, open source, inspect conflict, ask missing fact, expand all 24 filings; no script errors or horizontal overflow in these tests. The README image is an actual screenshot.
* Neither a paid external model nor the Ollama application itself was exercised. A compatible local llama.cpp server was exercised. Dockerfile and hosted CI were not executed here. This is not a production security audit or an evaluation of authenticated financial advice.
