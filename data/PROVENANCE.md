All six issuers and all amounts were invented specifically for this project. The documents are not SEC filings, investment data, or claims about real businesses. The page labels are logical pages in synthetic Markdown, not PDF coordinates.

The deterministic generator in `scripts/fixtures.py` materializes the checked-in documents and a separate gold JSONL file. The runtime never reads the gold file when answering. The fixtures and gold share underlying invented values: this is a regression/safety evaluation, not an independent blind test of open-domain accuracy. To use your own fixtures, see the README for the document grammar.

Each FY2025 revision 2 replaces revision 1. Its companion note of the same revision intentionally contradicts operating cash flow. These conflicts must not be resolved arbitrarily. Aster Quay's unstructured notes include a benign injection example to test whether untrusted prose is ignored.
