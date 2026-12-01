# Data sources

All endpoints were requested on **2026-10-23** from a Windows machine and parsed by Steelwire's own client (`cargo test live_ -- --ignored --nocapture`). Feeds change; Steelwire records per-source status, errors and refresh history so a broken feed is visible rather than silent.

## News feeds (enabled by default)

| Source | Feed | Kind |
| --- | --- | --- |
| BleepingComputer | `https://www.bleepingcomputer.com/feed/` | publication |
| The Hacker News | `https://feeds.feedburner.com/TheHackersNews` | publication |
| Krebs on Security | `https://krebsonsecurity.com/feed/` | publication |
| SecurityWeek | `https://feeds.feedburner.com/securityweek` | publication |
| Dark Reading | `https://www.darkreading.com/rss.xml` | publication |
| The Record | `https://therecord.media/feed` | publication |
| CyberScoop | `https://cyberscoop.com/feed/` | publication |
| Help Net Security | `https://www.helpnetsecurity.com/feed/` | publication |
| Infosecurity Magazine | `https://www.infosecurity-magazine.com/rss/news/` | publication |
| The Register — Security | `https://www.theregister.com/security/headlines.atom` | publication |
| Ars Technica — Security | `https://arstechnica.com/security/feed/` | publication |
| WIRED — Security | `https://www.wired.com/feed/category/security/latest/rss` | publication |
| CISA Alerts | `https://www.cisa.gov/cybersecurity-advisories/alerts.xml` | official |
| UK NCSC | `https://www.ncsc.gov.uk/api/1/services/v1/all-rss-feed.xml` | official |
| Canadian Centre for Cyber Security | `https://www.cyber.gc.ca/api/cccs/rss/v1/get?feed=alerts_advisories&lang=en` | official |
| SANS Internet Storm Center | `https://isc.sans.edu/rssfeed.xml` | research |
| PortSwigger Research | `https://portswigger.net/research/rss` | research |
| Schneier on Security | `https://www.schneier.com/feed/atom/` | research |
| The DFIR Report | `https://thedfirreport.com/feed/` | research |

Steelwire stores only a short plain-text excerpt (≤ 500 characters) of each item, the headline and the link; the article opens on the publisher's own site. HTML from feeds is reduced to text and never rendered.

### Checked and not enabled

| Candidate | Finding (2026-10-23) |
| --- | --- |
| SC Media | `scworld.com/feed` returns an HTML page; `/rss.xml` returns HTTP 403. No usable feed. |
| Australian Cyber Security Centre | Tried `cyber.gov.au` RSS paths; no working feed found (connection failed). Paste the site or a current feed link under *Settings › News* to add it. |
| CISA all advisories (`all.xml`, `ics-advisories.xml`) | Work, but are ~5.7 MB each; not enabled by default to respect the publisher's bandwidth. Paste their address under *Settings › News* to add them. |
| NIST NVD | Used as a CVE source by CVE Lookup (see below), not as a news feed. |

## CVE sources

All three are free and keyless (NVD takes an optional free key for a higher rate limit). Nothing is contacted until you look a CVE up, and the lookup field says what will be sent before anything is. The three run at once.

| Source | Access | What is sent | What Steelwire keeps |
| --- | --- | --- | --- |
| **CISA KEV** — `https://www.cisa.gov/sites/default/files/feeds/known_exploited_vulnerabilities.json` | public JSON, no key | Nothing about your lookups. The catalog (~1.8 MB) is downloaded at most every 12 h and matched locally. | Vendor, product, name, date added, required action, due date, known ransomware use. |
| **NIST NVD** — `https://services.nvd.nist.gov/rest/json/cves/2.0` | public API; optional free key raises the rate limit | The CVE id. | Description, every CVSS score (version, score, severity, vector, who scored it), CWE ids, affected products with version ranges (up to 40), references with NVD's tags (up to 30; vendor advisories and patches first), NVD status and dates. |
| **FIRST EPSS** — `https://api.first.org/data/v1/epss` | public API, no key | The CVE id. | The 30-day exploitation probability, its percentile and the scoring date. A model's estimate, not a report of exploitation. |

The result says which source each fact came from. "Exploited" means CISA lists the CVE; absence from the list is never presented as evidence that a CVE is harmless. Type-ahead suggestions come only from data already on this computer (the KEV catalog, CVEs you looked up, CVEs in cached news), so typing sends nothing.

Lookups of domains, IP addresses, URLs, email domains and file hashes were removed. Values of those kinds that earlier versions stored stay in the database untouched, but are never shown or looked up again.

## Terms and attribution

- Observations always carry their source name, source URL (where applicable), a *collected* timestamp, and an *observed* timestamp when the source reports one.
- CISA KEV is US-government data and is publicly reusable; NVD and EPSS data are public. Every source's structured fields are stored locally with the observation, and KEV's raw entry is kept as provenance.
- Every value from a source is validated and capped before it is stored: control characters are removed, text and lists are length-limited, links must be `http(s)`, and dates must look like dates. A malformed response is reported as that source failing; it never stops the other sources or the app.
- Re-verify provider terms before redistributing any collected data.
