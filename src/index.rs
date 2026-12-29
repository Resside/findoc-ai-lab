use crate::Result;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::Path;

pub const METRICS: [(&str, &[&str]); 5] = [
    ("Revenue", &["revenue", "net revenue", "net sales", "sales"]),
    (
        "Operating income",
        &["operating income", "operating profit"],
    ),
    (
        "Operating cash flow",
        &[
            "operating cash flow",
            "cash from operations",
            "cash flow from operations",
        ],
    ),
    (
        "Capital expenditure",
        &[
            "capital expenditure",
            "capital spending",
            "capital expenditures",
            "capex",
        ],
    ),
    (
        "Staff headcount",
        &[
            "staff headcount",
            "headcount",
            "number of employees",
            "employee count",
            "employees",
        ],
    ),
];

#[derive(Debug, Deserialize, Serialize)]
pub struct Filing {
    pub id: String,
    pub issuer: String,
    pub year: i32,
    pub revision: u32,
}
#[derive(Clone, Debug, Serialize)]
pub struct Evidence {
    pub doc: String,
    pub page: u32,
    pub section: String,
    pub line: u32,
    pub quote: String,
    pub value: String,
    pub revision: u32,
}
pub struct Index {
    db: Connection,
    pub issuers: Vec<String>,
}

impl Index {
    pub fn load(dir: &Path) -> Result<Self> {
        let mut files = std::fs::read_dir(dir)?
            .map(|e| e.map(|e| e.path()))
            .collect::<std::io::Result<Vec<_>>>()?;
        files.sort();
        let db = Connection::open_in_memory()?;
        db.execute_batch("CREATE TABLE docs(id TEXT PRIMARY KEY,issuer TEXT NOT NULL,year INT,revision INT,body TEXT);
          CREATE VIRTUAL TABLE facts USING fts5(metric,quote,doc UNINDEXED,page UNINDEXED,section UNINDEXED,line UNINDEXED,value UNINDEXED);")?;
        let tx = db.unchecked_transaction()?;
        let mut names = BTreeSet::new();
        for path in files
            .iter()
            .filter(|p| p.extension().and_then(|v| v.to_str()) == Some("md"))
        {
            let text = std::fs::read_to_string(path)?;
            let raw = text
                .lines()
                .next()
                .and_then(|l| l.strip_prefix("<!-- "))
                .and_then(|l| l.strip_suffix(" -->"))
                .ok_or("missing filing metadata")?;
            let f: Filing = serde_json::from_str(raw)?;
            if f.id.is_empty()
                || f.id.len() > 120
                || !f
                    .id
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
                || path.file_stem().and_then(|v| v.to_str()) != Some(f.id.as_str())
                || f.issuer.is_empty()
                || f.revision == 0
            {
                return Err("invalid filing identity".into());
            }
            tx.execute(
                "INSERT INTO docs VALUES (?,?,?,?,?)",
                params![f.id, f.issuer, f.year, f.revision, text],
            )?;
            names.insert(f.issuer);
            let mut location: Option<(u32, &str)> = None;
            for (idx, line) in text.lines().enumerate() {
                if let Some(h) = line.strip_prefix("## ") {
                    let (p, s) = h
                        .strip_prefix('p')
                        .and_then(|s| s.split_once(" | "))
                        .ok_or("invalid page heading")?;
                    let p: u32 = p.parse()?;
                    if p == 0 || s.is_empty() {
                        return Err("invalid page heading".into());
                    }
                    location = Some((p, s));
                    continue;
                }
                let Some((label, v)) = line
                    .strip_prefix("- ")
                    .and_then(|l| l.strip_suffix('.'))
                    .and_then(|l| l.split_once(": "))
                else {
                    continue;
                };
                if !METRICS.iter().any(|(m, _)| *m == label) {
                    continue;
                }
                let (p, s) = location.ok_or("fact before page heading")?;
                let numeric = if label == "Staff headcount" {
                    v.strip_suffix(" employees")
                } else {
                    v.strip_prefix("USD ")
                        .and_then(|s| s.strip_suffix(" million"))
                };
                if !numeric.is_some_and(|s| {
                    !s.is_empty()
                        && s.bytes().all(|b| b.is_ascii_digit())
                        && s.parse::<u64>().is_ok()
                }) {
                    return Err("invalid fact value or unit".into());
                }
                tx.execute("INSERT INTO facts(metric,quote,doc,page,section,line,value) VALUES(?,?,?,?,?,?,?)",params![label,line.trim_start_matches("- "),f.id,p,s,idx+1,v])?;
            }
        }
        tx.commit()?;
        if names.is_empty() {
            return Err("no filings".into());
        }
        Ok(Self {
            db,
            issuers: names.into_iter().collect(),
        })
    }
    pub fn document(&self, id: &str) -> Result<Option<String>> {
        use rusqlite::OptionalExtension;
        Ok(self
            .db
            .query_row("SELECT body FROM docs WHERE id=?", [id], |r| r.get(0))
            .optional()?)
    }
    pub fn manifest(&self) -> Result<Vec<Filing>> {
        let mut q = self
            .db
            .prepare("SELECT id,issuer,year,revision FROM docs ORDER BY issuer,year,revision,id")?;
        let v = q
            .query_map([], |r| {
                Ok(Filing {
                    id: r.get(0)?,
                    issuer: r.get(1)?,
                    year: r.get(2)?,
                    revision: r.get(3)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(v)
    }
    pub fn evidence(&self, issuer: &str, year: i32, metric: &str) -> Result<Vec<Evidence>> {
        // Determine the latest edition over all filings BEFORE ranking or filtering by metric.
        let mut q=self.db.prepare("SELECT f.doc,f.page,f.section,f.line,f.quote,f.value,d.revision
          FROM facts f JOIN docs d ON d.id=f.doc WHERE facts MATCH ?1 AND f.metric=?2
          AND d.issuer=?3 AND d.year=?4 AND d.revision=(SELECT MAX(revision) FROM docs WHERE issuer=?3 AND year=?4)
          ORDER BY bm25(facts),f.doc,f.line")?;
        let out = q
            .query_map(
                params![format!("metric:\"{}\"", metric), metric, issuer, year],
                |r| {
                    Ok(Evidence {
                        doc: r.get(0)?,
                        page: r.get(1)?,
                        section: r.get(2)?,
                        line: r.get(3)?,
                        quote: r.get(4)?,
                        value: r.get(5)?,
                        revision: r.get(6)?,
                    })
                },
            )?
            .collect::<rusqlite::Result<_>>()?;
        Ok(out)
    }
}
