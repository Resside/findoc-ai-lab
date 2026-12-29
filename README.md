# FinDoc AI Lab

**A local evidence desk for financial questions.** Ask for a reported figure, inspect the exact source line, and see conflicting filings side by side rather than getting a plausible guess. Rust handles document ingestion, retrieval, model I/O, evidence validation, evaluation and the HTTP service.

![Web demo showing a financial answer and its source](docs/evidence-desk.png)

**Try it:** “What was Aster Quay's revenue in FY2025?” → **USD 158 million**, Aster Quay's revision 2 filing, page 2 / Performance. The superseded version says USD 140 million. “Give me Brindle Loom's cash from operations in 2025” returns **no answer**, with both contradictory current sources.

## Run locally

From the repository root with Rust 1.89+ and a C compiler:

```sh
cargo run --locked --release -- serve
```

Open <http://127.0.0.1:8080>. No API account, database server or model required. The initial Rust build downloads dependencies; the resulting executable runs offline with the supplied `data/` directory. **Default mode is a deterministic extractor, not an LLM.** Alternatively, with Docker:

```sh
docker build -t findoc . && docker run --rm -p 127.0.0.1:8080:8080 findoc
```

| Command | Purpose |
| --- | --- |
| `cargo run --locked -- ask "Aster Quay net sales 2025"` | Answer and citation as JSON |
| `cargo run --locked -- filings` | List indexed filings and revisions |
| `cargo run --locked --release -- bench` | Evaluate the 106 checked-in questions |
| `cargo test --locked` | Run regression and negative tests |

For a practical code walkthrough in Russian, see [Разбор проекта](docs/GUIDE.ru.md).

## Under the hood

1. **Ingest.** Read local Markdown with a JSON metadata header and logical page headings. Typed financial rows go into an in-memory SQLite FTS5 index; unstructured comments stay in the source document but are not model instructions. File ID must match the metadata ID. Monetary values and headcounts have distinct accepted units.
2. **Scope.** Parse one known issuer, one fiscal year and one of five canonical metric types. Resolve common wordings such as “net sales”, “capex”, or “cash from operations”. Reject unknown qualifiers rather than quietly answering a different question.
3. **Retrieve.** Select the **latest whole-document revision first**, then run FTS5 with a canonical metric phrase and order by BM25. SQL metadata filters enforce issuer/year. On a small, well-labelled corpus, a local lexical index is easier to audit than an embedding service. BM25 orders matching evidence; it does not resolve contradictions or infer new metrics.
4. **Decide.** No supporting rows → abstain. Same-revision sources disagree → abstain and return both under `conflicting_sources`. No silent fallback to a stale document. In baseline mode, return the value verbatim. In optional model mode, send only the question and matching fact rows to a compatible chat endpoint.
5. **Validate.** Accepted model output must identify a retrieved source index and reproduce its value **including unit** exactly, allowing only outer whitespace and one sentence-ending period. Invented sources, free text, invalid JSON or a different number trigger abstention with no answer citation. Transport errors are errors, never presented as successful abstentions. Source links are built by Rust, not by the model.

```text
Markdown → SQLite metadata + FTS → scoped retrieval → revision/conflict gate
                                                         ├─ extract value
                                                         └─ local model → validate
                                                               ↓
                                                    value + inspectable citation
```

### Data contract

The dataset has **24 fictional filings / six fictional issuers / two fiscal years**. FY2025 includes a revision and a parallel note at the same revision. A synthetic page heading is not a PDF coordinate. One page contains an intentionally untrusted editorial instruction. [Dataset provenance](data/PROVENANCE.md) and [fixture generator](scripts/fixtures.py).

Example document named `new-issuer-2026-r1.md`:

```md
<!-- {"id":"new-issuer-2026-r1","issuer":"New Issuer","year":2026,"revision":1} -->
# New Issuer: annual summary
## p2 | Performance
- Revenue: USD 53 million.
```

Use a dedicated directory and set `FINDOC_DOCS` to it. Supported labels: Revenue, Operating income, Operating cash flow, Capital expenditure (all nonnegative integer USD millions), and Staff headcount (integer employees). Existing issuers are discovered from metadata. Unsupported prose is not converted into “facts”. Metadata and source files must themselves be trustworthy; this system cannot verify a filing's authenticity.

## Optional model mode

The model is never called unless `FINDOC_MODE=llm`. Configure a **local** chat-completions endpoint with structured output support. For example, with Ollama listening on port 11434, set `FINDOC_MODEL` to the exact name you already installed:

```sh
FINDOC_MODE=llm FINDOC_MODEL=your-installed-model cargo run --locked --release -- serve
```

PowerShell: `$env:FINDOC_MODE="llm"; $env:FINDOC_MODEL="your-installed-model"; cargo run --locked --release -- serve`. The default endpoint is `http://127.0.0.1:11434/v1/chat/completions`. Specify `FINDOC_ENDPOINT` for another port or compatible provider. `FINDOC_FORMAT=schema` constrains the response **structure only**, not the correct value. `FINDOC_FORMAT=json` requests a plain JSON object. The same validator is used in either mode and never falls back to baseline when the model fails. Set `FINDOC_VALUE_MATCH=strict` to reproduce the original byte-for-byte check; the default `punctuation` admits only outer whitespace and one trailing period. The program always returns the canonical value from the filing.

[Local CPU experiment](docs/EXPERIMENT.md): model and engine versions, commands, actual results and failures. The model weights are **not included**. An external compatible service is optional: HTTPS plus explicit `FINDOC_ALLOW_REMOTE=1` are required; set `FINDOC_API_KEY` only in your environment. This discloses the question and retrieved rows to that provider and may incur charges. Never point it at private filings without authorization. No remote inference was used in the published comparison.

## Evaluation

Gold records are separate from retrieval inputs. Cases: **54 direct, 24 paraphrases, 6 revision-specific, 6 conflicting, 16 unsupported**. Of 106 questions, 84 have an answer and 22 require abstention. The fixture corpus and questions share a generator; perfect baseline scores demonstrate regression coverage of this chosen contract, not general finance-QA or ML accuracy.

[Read the comparison](docs/EXPERIMENT.md). Machine-readable reports under [reports/](reports/) include failures by ID and gold/actual value. No estimated provider charges or fabricated “tokens per dollar”.

* **Accuracy:** correct exact value or correct abstention / all questions. **Answerable exact match:** exact value / answerable questions.
* **Coverage:** answers emitted / all questions. **Citation precision:** returned answer citations whose document, page, section, original line and value match the gold evidence / all returned answer citations; null if no citations. Conflict links are evidence of disagreement, not answer citations.
* **Abstention recall:** correctly declined / should decline. **Abstention precision:** correctly declined / all declined. High recall alone can hide a model that declines everything; read coverage alongside it.
* **Latency:** nearest-rank p50/p95 and max over the complete query path after indexing; less expensive pre-model abstentions are included. Cold-start, model download and HTTP/UI round trip are excluded. Timings are machine/load-specific. Cost is null when no billing telemetry exists.

## HTTP and verification

`GET /` UI · `GET /health` mode · `GET /api/filings` catalog · `GET /docs/{id}` source text · `POST /api/ask` with `{"question":"Aster Quay 2025 revenue"}`. JSON response: status, answer or reason, citations, conflicting_sources, mode, latency_us. Endpoint binds to loopback by default. Local, single-worker demo; not a multi-tenant production service.

```sh
cargo test --locked && cargo build --locked && python3 scripts/smoke.py
```

The smoke test starts its own real server, follows source links, checks unsupported requests and exercises the model adapter with a clearly labelled local stub. The checked-in **model benchmark is real inference, not this stub**. Optional Playwright UI checks (install Playwright and its Chromium first): start the Rust server, then run `python3 scripts/browser_smoke.py`. CI configuration also checks formatting, Clippy and fixture regeneration. Docker and hosted GitHub Actions are supplied but were not executed as part of the local run.

## Scope and next experiments

This is constrained English QA over templated Markdown, not general PDF extraction, an embedding retriever, financial advice or a production RAG service. It does not answer arbitrary multi-hop questions, compute ratios, interpret accounting notes, authenticate source authors, recognise arbitrary synonyms, or support currencies/negative values outside the documented grammar. The predictable fixture structure strongly favours the extractor. A next experiment is a separately annotated held-out collection of real filings with document-level splits, before expanding the parser or claiming real-world accuracy.

**Provenance:** an AI-assisted educational portfolio project. It is not commercial Rust/AI engineering experience or evidence that its owner trained a language model. Code and synthetic data are available under the [MIT license](LICENSE); external models retain their original licenses.
