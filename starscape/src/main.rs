//! Set a NASA/ESA/CSA space telescope picture as the sway wallpaper.

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::hash::{BuildHasher, RandomState};
use std::io::{self, BufRead, Read, Write};
use std::net::{SocketAddr, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail};
use clap::{Parser, ValueEnum};
use regex::Regex;
use serde::{Deserialize, Serialize};

const ABOUT: &str = "\
Set a NASA/ESA/CSA space telescope picture as the sway wallpaper.

The pictures come from:

- webb, hubble: the ESA/Webb and ESA/Hubble archives, which publish the press
  images of both telescopes at full resolution (CC BY 4.0).
- eso: the European Southern Observatory (VLT, VISTA, VST, ALMA).
- noirlab: NSF NOIRLab (Rubin Observatory, Gemini, Kitt Peak, CTIO).
- roman: the Nancy Grace Roman Space Telescope images on science.nasa.gov.

Only photographs that are large enough for a 5K screen (5120x2880) or a 49\"
curved ultrawide (5120x1440) are offered; charts, illustrations and annotated
versions are skipped.

    starscape                  set the newest picture
    starscape list -t webb     list the pictures, newest first
    starscape pick             choose one with fzf
    starscape random           set a random picture
    starscape set webb:potm2611a
    starscape daemon           change the picture every 30 minutes
    starscape next             switch to the next picture now

The daemon shows the newest pictures that were not shown yet and keeps the
next one downloaded, so that switching is instant.

The picture is saved to $XDG_DATA_HOME/starscape/bg (default
~/.local/share/starscape/bg), which sway/config loads on start-up.";

/// Wide enough for a 5K screen or a 49" curved ultrawide. Larger pictures are
/// scaled down to cover this, so that sway does not have to load a 400
/// megapixel image.
const SCREEN: (u64, u64) = (5120, 2880);
/// Some panoramas are gigapixel images of more than a GB.
const MAX_BYTES: u64 = 300 << 20;
/// Compressed bytes per pixel, below which a picture is mostly empty.
const MIN_DENSITY: f64 = 0.02;
/// Parallel requests in total and per site. NOIRLab's firewall challenges
/// bursts of requests.
const WORKERS: usize = 16;
const PER_HOST: usize = 4;
const USER_AGENT: &str = "starscape (https://github.com/aignas/dotfiles)";
const ROMAN: &str = "https://science.nasa.gov/wp-json/wp/v2/media";

/// Titles of annotated versions, charts, hardware photos and the like, which
/// are not pretty.
static EXCLUDE: Pattern = LazyLock::new(|| {
    Regex::new(
        r"(?i)compass|annotated|label|spectrum|spectra|graph|chart|diagram|comparison|illustration|artist|impression|infographic|light curve|data|scale|plot|screenshot|podcast|thumb|clean ?room|spacecraft|launch|still|portrait|grism",
    )
});

static ENTRY: Pattern = LazyLock::new(|| {
    Regex::new(r"id: '([^']+)',\s*title: '((?:[^'\\]|\\.)*)',\s*width: (\d+),\s*height: (\d+)")
});
static SCRIPT: Pattern = LazyLock::new(|| Regex::new(r"(?s)<script.*?</script>"));
static TAG: Pattern = LazyLock::new(|| Regex::new(r"<[^>]+>"));
static DMY: Pattern = LazyLock::new(|| Regex::new(r"^(\d+) (\w+) (\d{4})"));
static MDY: Pattern = LazyLock::new(|| Regex::new(r"^(\w+)\.? (\d+), (\d{4})"));
static SIZE: Pattern = LazyLock::new(|| Regex::new(r"^([\d,]+) x ([\d,]+) px"));

/// A regular expression that is compiled on first use. A test makes sure that
/// all of them compile.
type Pattern = LazyLock<Result<Regex, regex::Error>>;

fn pattern(p: &'static Pattern) -> Result<&'static Regex> {
    p.as_ref().map_err(|e| anyhow!("{e}"))
}

/// The text of a capture group, or "" if it did not match.
fn group<'t>(c: &regex::Captures<'t>, i: usize) -> &'t str {
    c.get(i).map_or("", |m| m.as_str())
}

fn excluded(title: &str) -> bool {
    pattern(&EXCLUDE).is_ok_and(|re| re.is_match(title))
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    // Nothing panics while holding a lock, so poisoning cannot happen.
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, ValueEnum, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Telescope {
    Webb,
    Hubble,
    Eso,
    Noirlab,
    Roman,
}

impl Telescope {
    const ARCHIVES: [Telescope; 4] = [Self::Webb, Self::Hubble, Self::Eso, Self::Noirlab];

    fn name(self) -> &'static str {
        match self {
            Self::Webb => "webb",
            Self::Hubble => "hubble",
            Self::Eso => "eso",
            Self::Noirlab => "noirlab",
            Self::Roman => "roman",
        }
    }

    fn archive(self) -> Option<Archive> {
        // These sites run the same archive software (djangoplicity).
        let (site, large, listing) = match self {
            Self::Webb => (
                "https://esawebb.org",
                "https://cdn.esawebb.org/archives/images/large/{}.jpg",
                "images/page/{}/",
            ),
            Self::Hubble => (
                "https://esahubble.org",
                "https://cdn.esahubble.org/archives/images/large/{}.jpg",
                "images/page/{}/",
            ),
            Self::Eso => (
                "https://www.eso.org/public",
                "https://cdn.eso.org/images/large/{}.jpg",
                "images/list/{}/",
            ),
            Self::Noirlab => (
                "https://noirlab.edu/public",
                "https://storage.noirlab.edu/media/archives/images/large/{}.jpg",
                "images/page/{}/",
            ),
            Self::Roman => return None,
        };
        Some(Archive {
            site,
            large,
            listing,
        })
    }
}

struct Archive {
    site: &'static str,
    /// The full resolution JPEG of a picture with the given id.
    large: &'static str,
    /// The path of a listing page with the given number.
    listing: &'static str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
struct Date(i32, u32, u32);

impl fmt::Display for Date {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{:04}-{:02}-{:02}", self.0, self.1, self.2)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Picture {
    telescope: Telescope,
    id: String,
    title: String,
    width: u64,
    height: u64,
    page: String,
    url: String,
    released: Option<Date>,
    bytes: u64,
}

impl Picture {
    fn key(&self) -> String {
        format!("{}:{}", self.telescope.name(), self.id)
    }

    fn suitable(&self) -> bool {
        let pixels = (self.width * self.height) as f64;
        // Mostly black, e.g. a single X-ray or radio layer of a
        // multi-wavelength image.
        let empty = self.bytes > 0 && pixels > 0.0 && (self.bytes as f64) / pixels < MIN_DENSITY;
        self.width >= SCREEN.0
            && self.width > self.height
            && self.bytes <= MAX_BYTES
            && !empty
            && !excluded(&self.title)
    }
}

impl fmt::Display for Picture {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let date = self.released.map_or("?".to_string(), |d| d.to_string());
        let size = format!("{}x{}", self.width, self.height);
        let mb = if self.bytes > 0 {
            format!("{}M", (self.bytes as f64 / (1 << 20) as f64).round())
        } else {
            "?".to_string()
        };
        write!(
            f,
            "{date}  {:<20} {size:>11} {mb:>5}  {}",
            self.key(),
            self.title
        )
    }
}

// HTTP

static AGENT: LazyLock<ureq::Agent> = LazyLock::new(|| {
    ureq::AgentBuilder::new()
        .user_agent(USER_AGENT)
        .resolver(ipv4_first)
        .timeout_connect(Duration::from_secs(10))
        .timeout_read(Duration::from_secs(120))
        .build()
});

/// Try the IPv4 addresses first. ureq tries the addresses one after the
/// other, so a site with an unreachable IPv6 address, e.g. esahubble.org on
/// some networks, would otherwise wait for the connect timeout on every
/// connection.
fn ipv4_first(netloc: &str) -> io::Result<Vec<SocketAddr>> {
    let mut addrs: Vec<SocketAddr> = netloc.to_socket_addrs()?.collect();
    addrs.sort_by_key(SocketAddr::is_ipv6);
    Ok(addrs)
}

/// A counting semaphore per host.
#[derive(Default)]
struct Slots {
    used: Mutex<usize>,
    freed: Condvar,
}

struct Permit(Arc<Slots>);

impl Drop for Permit {
    fn drop(&mut self) {
        *lock(&self.0.used) -= 1;
        self.0.freed.notify_one();
    }
}

static HOSTS: LazyLock<Mutex<HashMap<String, Arc<Slots>>>> = LazyLock::new(Default::default);

fn permit(url: &str) -> Permit {
    let slots = lock(&HOSTS)
        .entry(host(url).to_string())
        .or_default()
        .clone();
    {
        let mut used = lock(&slots.used);
        while *used >= PER_HOST {
            used = slots
                .freed
                .wait(used)
                .unwrap_or_else(PoisonError::into_inner);
        }
        *used += 1;
    }
    Permit(slots)
}

/// Sites that rate limited this run, which are not asked again.
static LIMITED: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(Default::default);

/// The error for requests to a site that rate limited this run already, which
/// is not reported again.
#[derive(Debug)]
struct Skipped;

impl fmt::Display for Skipped {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "skipped, the site rate limited this run")
    }
}

impl std::error::Error for Skipped {}

fn host(url: &str) -> &str {
    let rest = url.split("://").nth(1).unwrap_or(url);
    rest.split('/').next().unwrap_or(rest)
}

fn call(req: ureq::Request) -> Result<ureq::Response> {
    let url = req.url().to_string();
    if lock(&LIMITED).contains(host(&url)) {
        return Err(Skipped.into());
    }
    let resp = req.call().with_context(|| url.clone())?;
    if resp.header("x-amzn-waf-action").is_some() {
        lock(&LIMITED).insert(host(&url).to_string());
        bail!(
            "{}: rate limited, skipping it until the next run",
            host(&url)
        );
    }
    Ok(resp)
}

fn get(url: &str) -> Result<String> {
    let _permit = permit(url);
    let mut text = String::new();
    call(AGENT.get(url))?
        .into_reader()
        .read_to_string(&mut text)
        .with_context(|| url.to_string())?;
    Ok(text)
}

fn content_length(url: &str) -> Result<u64> {
    let _permit = permit(url);
    let resp = call(AGENT.head(url))?;
    Ok(resp
        .header("Content-Length")
        .and_then(|l| l.parse().ok())
        .unwrap_or(0))
}

/// Read the width and height from the start of a JPEG or PNG file and return
/// them with the file size.
fn image_size(url: &str) -> Result<(u64, u64, u64)> {
    const HEAD: usize = 128 << 10;
    let _permit = permit(url);
    let resp = call(
        AGENT
            .get(url)
            .set("Range", &format!("bytes=0-{}", HEAD - 1)),
    )?;
    let total = resp
        .header("Content-Range")
        .and_then(|r| r.rsplit('/').next())
        .and_then(|t| t.parse().ok())
        .unwrap_or(0);
    let mut data = Vec::with_capacity(HEAD);
    resp.into_reader()
        .take(HEAD as u64)
        .read_to_end(&mut data)?;
    let (width, height) = dimensions(&data);
    Ok((width, height, total))
}

fn dimensions(data: &[u8]) -> (u64, u64) {
    let byte = |i: usize| data.get(i).copied();
    let be16 = |i: usize| Some(u16::from_be_bytes([byte(i)?, byte(i + 1)?]) as u64);
    let be32 = |i: usize| Some(u32::from_be_bytes(data.get(i..i + 4)?.try_into().ok()?) as u64);
    let size = || -> Option<(u64, u64)> {
        if data.starts_with(b"\x89PNG") {
            return Some((be32(16)?, be32(20)?));
        }
        // Walk the JPEG segments up to the start of frame, skipping the
        // others, e.g. the EXIF thumbnail, by their length.
        let mut i = 2;
        while byte(i)? == 0xFF {
            let marker = byte(i + 1)?;
            if (0xC0..=0xCF).contains(&marker) && ![0xC4, 0xC8, 0xCC].contains(&marker) {
                return Some((be16(i + 7)?, be16(i + 5)?));
            }
            i += 2 + be16(i + 2)? as usize;
        }
        None
    };
    size().unwrap_or((0, 0))
}

// ESA/Webb, ESA/Hubble, ESO and NOIRLab

fn esa(telescope: Telescope, archive: &Archive, id: &str) -> Picture {
    Picture {
        telescope,
        id: id.to_string(),
        title: id.to_string(),
        width: 0,
        height: 0,
        page: format!("{}/images/{id}/", archive.site),
        url: archive.large.replace("{}", id),
        released: None,
        bytes: 0,
    }
}

/// Return a page of the archive, newest first.
fn esa_listing(telescope: Telescope, page: usize) -> Result<Vec<Picture>> {
    let archive = telescope
        .archive()
        .ok_or_else(|| anyhow!("{} is not an archive", telescope.name()))?;
    let path = archive.listing.replace("{}", &page.to_string());
    let text = get(&format!("{}/{path}?sort=-release_date", archive.site))?;
    Ok(pattern(&ENTRY)?
        .captures_iter(&text)
        .map(|c| {
            let mut pic = esa(telescope, &archive, group(&c, 1));
            pic.title =
                html_escape::decode_html_entities(&group(&c, 2).replace("\\'", "'")).into_owned();
            pic.width = group(&c, 3).parse().unwrap_or(0);
            pic.height = group(&c, 4).parse().unwrap_or(0);
            pic
        })
        .collect())
}

/// Return the metadata from the side bar of the picture's page.
fn esa_fields(pic: &Picture) -> Result<HashMap<String, String>> {
    let text = get(&pic.page)?;
    let text = pattern(&SCRIPT)?.replace_all(&text, "");
    let text = pattern(&TAG)?.replace_all(&text, "\n");
    let text = html_escape::decode_html_entities(&text);
    let lines: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();

    let mut fields: HashMap<String, String> = lines
        .iter()
        .zip(lines.iter().skip(1))
        .filter_map(|(k, v)| Some((k.strip_suffix(':')?.to_string(), v.to_string())))
        .collect();
    let title = lines
        .first()
        .map_or(pic.id.as_str(), |l| l.split(" | ").next().unwrap_or(l));
    fields.insert("Title".into(), title.to_string());
    Ok(fields)
}

/// Parse "3 December 2026, 10:00" or "Dec. 11, 2026, 6 p.m.".
fn parse_date(text: &str) -> Option<Date> {
    let (day, month, year) = if let Some(c) = pattern(&DMY).ok()?.captures(text) {
        (group(&c, 1), group(&c, 2), group(&c, 3))
    } else {
        let c = pattern(&MDY).ok()?.captures(text)?;
        (group(&c, 2), group(&c, 1), group(&c, 3))
    };
    const MONTHS: [&str; 12] = [
        "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
    ];
    let prefix = month.get(..3)?.to_lowercase();
    let month = MONTHS.iter().position(|m| *m == prefix)? as u32 + 1;
    Some(Date(year.parse().ok()?, month, day.parse().ok()?))
}

fn apply_fields(pic: &mut Picture, fields: &HashMap<String, String>) {
    if let Some(title) = fields.get("Title") {
        pic.title = title.clone();
    }
    let size = fields
        .get("Size")
        .and_then(|s| pattern(&SIZE).ok()?.captures(s));
    if let Some(c) = size {
        pic.width = group(&c, 1).replace(',', "").parse().unwrap_or(0);
        pic.height = group(&c, 2).replace(',', "").parse().unwrap_or(0);
    }
    pic.released = fields.get("Release date").and_then(|d| parse_date(d));
}

/// Add the size, release date and file size, or return None if it is not an
/// observation.
fn esa_details(mut pic: Picture) -> Result<Option<Picture>> {
    let fields = esa_fields(&pic)?;
    // ESA/Webb, ESA/Hubble and NOIRLab call photographs "Observation". ESO
    // uses the type for the subject, e.g. "Nebula : Type : Star Formation",
    // leaves it empty for artwork and starts with "Unspecified" for
    // photographs of people and hardware.
    let kind = fields.get("Type").map_or("", String::as_str);
    if kind != "Observation" && (!kind.contains(" : ") || kind.starts_with("Unspecified")) {
        return Ok(None);
    }
    apply_fields(&mut pic, &fields);
    pic.bytes = content_length(&pic.url)?;
    Ok(Some(pic))
}

// Nancy Grace Roman Space Telescope on science.nasa.gov

#[derive(Deserialize)]
struct Media {
    id: u64,
    date: String,
    link: String,
    title: Rendered,
    source_url: String,
}

#[derive(Deserialize)]
struct Rendered {
    rendered: String,
}

fn roman(media: Media) -> Picture {
    let released = media.date.get(..10).and_then(|d| {
        let mut parts = d.split('-').map(|p| p.parse::<u32>().ok());
        Some(Date(parts.next()?? as i32, parts.next()??, parts.next()??))
    });
    Picture {
        telescope: Telescope::Roman,
        id: media.id.to_string(),
        title: html_escape::decode_html_entities(&media.title.rendered).into_owned(),
        width: 0,
        height: 0,
        page: media.link,
        // dynamicimage serves a scaled down version, content/dam the original.
        url: media
            .source_url
            .replace("/dynamicimage/assets/", "/content/dam/"),
        released,
        bytes: 0,
    }
}

/// Return a page of Roman pictures, newest first.
fn roman_listing(page: usize) -> Result<Vec<Picture>> {
    let url = format!(
        "{ROMAN}?search=roman&media_type=image&orderby=date&order=desc&per_page=100\
         &page={page}&_fields=id,date,link,title,source_url"
    );
    let media: Vec<Media> = serde_json::from_str(&get(&url)?).with_context(|| url.clone())?;
    Ok(media
        .into_iter()
        .filter(|m| {
            let src = m.source_url.to_lowercase();
            src.contains("/missions/rst/")
                && [".jpg", ".jpeg", ".png"]
                    .iter()
                    .any(|ext| src.ends_with(ext))
        })
        .map(roman)
        .collect())
}

fn roman_details(mut pic: Picture) -> Result<Option<Picture>> {
    if excluded(&pic.title) {
        return Ok(None);
    }
    (pic.width, pic.height, pic.bytes) = image_size(&pic.url)?;
    Ok(Some(pic))
}

// Common

/// Map in parallel and keep the order of the items.
fn par_map<T: Send, R: Send>(items: Vec<T>, f: impl Fn(T) -> R + Sync) -> Vec<R> {
    let next = AtomicUsize::new(0);
    let items: Vec<Mutex<Option<T>>> = items.into_iter().map(|i| Mutex::new(Some(i))).collect();
    let results: Vec<Mutex<Option<R>>> = items.iter().map(|_| Mutex::new(None)).collect();
    std::thread::scope(|s| {
        for _ in 0..WORKERS.min(items.len()) {
            s.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let (Some(item), Some(result)) = (items.get(i), results.get(i)) else {
                        break;
                    };
                    if let Some(item) = lock(item).take() {
                        *lock(result) = Some(f(item));
                    }
                }
            });
        }
    });
    // Every item is mapped exactly once, so no result is missing.
    results
        .into_iter()
        .filter_map(|r| r.into_inner().unwrap_or_else(PoisonError::into_inner))
        .collect()
}

/// Report the error, so that one unavailable site does not stop the others.
fn report<T: Default>(result: Result<T>) -> T {
    result.unwrap_or_else(|e| {
        if !e.is::<Skipped>() {
            eprintln!("starscape: {e:#}");
        }
        T::default()
    })
}

/// Return the suitable pictures, newest first.
///
/// The details of a picture need a request per picture, but do not change, so
/// they are cached. Only the listings are fetched on every run, which keeps
/// the sites from rate limiting the daemon.
fn find(store: &Store, telescopes: &[Telescope], pages: usize) -> Vec<Picture> {
    let jobs: Vec<(Telescope, usize)> = telescopes
        .iter()
        .flat_map(|&t| (1..=pages).map(move |p| (t, p)))
        .collect();
    let listings = par_map(jobs, |(t, p)| {
        let listing = match t {
            Telescope::Roman => roman_listing(p),
            _ => esa_listing(t, p),
        };
        (t, listing.is_ok(), report(listing))
    });
    let listed: HashSet<Telescope> = listings
        .iter()
        .filter(|(_, ok, _)| *ok)
        .map(|(t, _, _)| *t)
        .collect();
    // ESA listings know the size, Roman ones need a request for it.
    let candidates: Vec<Picture> = listings
        .into_iter()
        .flat_map(|(_, _, listing)| listing)
        .filter(|p| p.telescope == Telescope::Roman || p.suitable())
        .collect();

    let mut cache = store.read_cache();
    let (cached, new): (Vec<Picture>, Vec<Picture>) = candidates
        .into_iter()
        .partition(|p| cache.contains_key(&p.key()));
    let fetched = par_map(new, |p| {
        let key = p.key();
        let details = match p.telescope {
            Telescope::Roman => roman_details(p),
            _ => esa_details(p),
        };
        (key, details)
    });
    let mut found: Vec<Option<Picture>> = cached
        .iter()
        .map(|p| cache.get(&p.key()).cloned().flatten())
        .collect();
    let mut keep: HashSet<String> = cached.iter().map(Picture::key).collect();
    for (key, details) in fetched {
        // Only cache answers, not errors, which may be temporary.
        if let Some(details) = report(details.map(Some)) {
            cache.insert(key.clone(), details.clone());
            keep.insert(key);
            found.push(details);
        }
    }
    // Forget pictures that dropped out of the listings, but keep those of
    // sites that could not be listed this time.
    cache.retain(|key, _| {
        keep.contains(key)
            || key
                .split_once(':')
                .and_then(|(t, _)| Telescope::from_str(t, true).ok())
                .is_some_and(|t| !listed.contains(&t))
    });
    report(store.write_cache(&cache));

    // The same picture is sometimes uploaded as JPEG and PNG.
    let mut seen = HashSet::new();
    let mut pics: Vec<Picture> = found
        .into_iter()
        .flatten()
        .filter(|p| p.suitable())
        .filter(|p| seen.insert((p.telescope, p.title.clone(), p.width, p.height)))
        .collect();
    pics.sort_by_key(|p| std::cmp::Reverse(p.released));
    pics
}

fn by_key(key: &str) -> Result<Picture> {
    let (telescope, id) = match key.rsplit_once(':') {
        Some((t, id)) => {
            let t = Telescope::from_str(t, true).map_err(|e| anyhow!(e))?;
            (vec![t], id)
        }
        None => (Telescope::ARCHIVES.to_vec(), key),
    };
    for t in telescope {
        let found = match t.archive() {
            None => (|| -> Result<Picture> {
                let media: Media = serde_json::from_str(&get(&format!("{ROMAN}/{id}"))?)?;
                let mut pic = roman(media);
                (pic.width, pic.height, pic.bytes) = image_size(&pic.url)?;
                Ok(pic)
            })(),
            Some(archive) => (|| -> Result<Picture> {
                let mut pic = esa(t, &archive, id);
                let fields = esa_fields(&pic)?;
                apply_fields(&mut pic, &fields);
                Ok(pic)
            })(),
        };
        if let Ok(pic) = found {
            return Ok(pic);
        }
    }
    bail!("no picture {key:?}")
}

/// Where the pictures are kept: `bg` is the current wallpaper, which
/// sway/config loads on start-up, and `next` the one that the daemon switches
/// to next. Nothing else is kept.
struct Store {
    dir: PathBuf,
}

impl Store {
    fn new() -> Result<Self> {
        let data = std::env::var_os("XDG_DATA_HOME")
            .filter(|d| !d.is_empty())
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
            .ok_or_else(|| anyhow!("neither XDG_DATA_HOME nor HOME is set"))?;
        let dir = data.join("starscape");
        std::fs::create_dir_all(&dir).with_context(|| dir.display().to_string())?;
        let store = Self { dir };
        store.clean();
        Ok(store)
    }

    /// The details of the pictures by id, None for pictures that are not
    /// observations.
    fn read_cache(&self) -> HashMap<String, Option<Picture>> {
        std::fs::read(self.dir.join("cache.json"))
            .ok()
            .and_then(|data| serde_json::from_slice(&data).ok())
            .unwrap_or_default()
    }

    fn write_cache(&self, cache: &HashMap<String, Option<Picture>>) -> Result<()> {
        let tmp = self.dir.join(format!("cache.json.{}", std::process::id()));
        std::fs::write(&tmp, serde_json::to_vec(cache)?)?;
        std::fs::rename(tmp, self.dir.join("cache.json"))?;
        Ok(())
    }

    fn bg(&self) -> PathBuf {
        self.dir.join("bg")
    }

    fn next(&self) -> PathBuf {
        self.dir.join("next")
    }

    /// The id of the picture in `next`.
    fn next_key(&self) -> PathBuf {
        self.dir.join("next.key")
    }

    /// The ids of the pictures shown since all were shown, the current one
    /// last.
    fn shown(&self) -> PathBuf {
        self.dir.join("shown")
    }

    fn read_shown(&self) -> Vec<String> {
        std::fs::read_to_string(self.shown())
            .unwrap_or_default()
            .lines()
            .map(str::to_string)
            .collect()
    }

    fn mark_shown(&self, key: &str) -> Result<()> {
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.shown())?;
        writeln!(file, "{key}")?;
        Ok(())
    }

    /// Remove what interrupted downloads left behind and the location that
    /// older versions used.
    fn clean(&self) {
        let entries = std::fs::read_dir(&self.dir).into_iter().flatten().flatten();
        for entry in entries {
            let name = entry.file_name().to_string_lossy().into_owned();
            let Some(pid) = name
                .strip_prefix(".starscape-")
                .or_else(|| name.strip_prefix("cache.json."))
            else {
                continue;
            };
            // Leave the files of a running starscape alone.
            if Path::new("/proc").join(pid).exists() {
                continue;
            }
            let _ = std::fs::remove_dir_all(entry.path());
            let _ = std::fs::remove_file(entry.path());
        }
        if let Some(data) = self.dir.parent() {
            let _ = std::fs::remove_file(data.join("sway/bg"));
            let _ = std::fs::remove_dir(data.join("sway"));
        }
    }

    /// Download the picture, scale it and move it to `dest`, so that sway
    /// never sees a partially written file.
    fn download(&self, pic: &Picture, dest: &Path) -> Result<()> {
        let tmp = self.dir.join(format!(".starscape-{}", std::process::id()));
        std::fs::create_dir_all(&tmp)?;
        let result = (|| -> Result<()> {
            let orig = tmp.join("orig");
            let mut reader = call(AGENT.get(&pic.url))?.into_reader();
            io::copy(&mut reader, &mut std::fs::File::create(&orig)?)
                .with_context(|| pic.url.clone())?;
            std::fs::rename(resize(&orig)?, dest)?;
            Ok(())
        })();
        let _ = std::fs::remove_dir_all(&tmp);
        result
    }
}

fn run(cmd: &mut Command) -> Result<String> {
    let out = cmd
        .stderr(Stdio::inherit())
        .output()
        .with_context(|| format!("{cmd:?}"))?;
    if !out.status.success() {
        bail!("{cmd:?}: {}", out.status);
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Scale the picture down to just cover SCREEN, `fill` crops the rest.
///
/// The size is read from the downloaded file, as the archive metadata may
/// describe a different version of the picture.
fn resize(orig: &Path) -> Result<PathBuf> {
    let header = |field: &str| -> Result<u64> {
        Ok(
            run(Command::new("vipsheader").arg("-f").arg(field).arg(orig))?
                .trim()
                .parse()?,
        )
    };
    let (width, height) = match (header("width"), header("height")) {
        (Ok(w), Ok(h)) => (w, h),
        (Err(e), _) | (_, Err(e)) => {
            eprintln!("starscape: using the picture unscaled: {e:#}");
            return Ok(orig.to_path_buf());
        }
    };
    let scale = (SCREEN.0 as f64 / width as f64).max(SCREEN.1 as f64 / height as f64);
    if scale >= 1.0 {
        return Ok(orig.to_path_buf());
    }

    let out = orig.with_file_name("bg.jpg");
    run(Command::new("vips")
        .arg("thumbnail")
        .arg(orig)
        .arg(format!("{}[Q=92]", out.display()))
        .arg((width as f64 * scale).ceil().to_string())
        .arg("--height")
        .arg((height as f64 * scale).ceil().to_string())
        .args(["--size", "down"]))?;
    Ok(out)
}

fn describe(pic: &Picture) {
    let mut out = io::stdout().lock();
    let _ = writeln!(
        out,
        "{} ({}x{})\n{}",
        pic.title, pic.width, pic.height, pic.page
    );
    let _ = out.flush();
}

/// Show the current wallpaper.
fn show(store: &Store) -> Result<()> {
    if std::env::var_os("SWAYSOCK").is_some() {
        run(Command::new("swaymsg")
            .args(["output", "*", "bg"])
            .arg(store.bg())
            .arg("fill"))?;
    }
    Ok(())
}

/// Set the picture as the wallpaper now.
fn apply(store: &Store, pic: &Picture) -> Result<()> {
    describe(pic);
    store.download(pic, &store.bg())?;
    store.mark_shown(&pic.key())?;
    show(store)
}

/// Download the newest picture that was not shown yet to `next`, unless
/// there already is one.
fn prepare_next(store: &Store, telescopes: &[Telescope], pages: usize) -> Result<()> {
    if store.next().exists() && store.next_key().exists() {
        return Ok(());
    }
    let pics = find(store, telescopes, pages);
    let mut shown = store.read_shown();
    let current = shown.last().cloned();
    let mut fresh = pics.iter().filter(|p| !shown.contains(&p.key()));
    let pic = match fresh.next() {
        Some(pic) => pic,
        None => {
            // All were shown, start over, but do not repeat the current one.
            shown.clear();
            std::fs::write(
                store.shown(),
                current
                    .as_deref()
                    .map_or(String::new(), |c| format!("{c}\n")),
            )?;
            pics.iter()
                .find(|p| Some(p.key()) != current)
                .ok_or_else(|| anyhow!("no suitable picture found"))?
        }
    };
    eprintln!("starscape: next: {}", pic.key());
    store.download(pic, &store.next())?;
    std::fs::write(store.next_key(), pic.key())?;
    Ok(())
}

/// Switch to the picture in `next`.
fn switch(store: &Store) -> Result<()> {
    let key =
        std::fs::read_to_string(store.next_key()).context("no next picture downloaded yet")?;
    std::fs::rename(store.next(), store.bg())?;
    std::fs::remove_file(store.next_key())?;
    store.mark_shown(key.trim())?;
    eprintln!("starscape: showing {}", key.trim());
    show(store)
}

/// Change the wallpaper every `interval`, always keeping the next picture
/// downloaded, so that switching is instant.
fn daemon(store: &Store, telescopes: &[Telescope], pages: usize, interval: Duration) -> Result<()> {
    const RETRY: Duration = Duration::from_secs(5 * 60);
    let lock = std::fs::File::create(store.dir.join("lock"))?;
    if lock.try_lock().is_err() {
        bail!("already running");
    }
    let mut due = if store.bg().exists() {
        show(store)?;
        Instant::now() + interval
    } else {
        Instant::now()
    };
    loop {
        if let Err(e) = prepare_next(store, telescopes, pages) {
            eprintln!("starscape: {e:#}");
            std::thread::sleep(RETRY);
            continue;
        }
        std::thread::sleep(due.saturating_duration_since(Instant::now()));
        // `starscape next` may have used the picture in the meantime.
        if let Err(e) = prepare_next(store, telescopes, pages).and_then(|()| switch(store)) {
            eprintln!("starscape: {e:#}");
            due = Instant::now() + RETRY;
            continue;
        }
        due = Instant::now() + interval;
    }
}

fn pick(pics: &[Picture]) -> Result<Option<&Picture>> {
    let lines: Vec<String> = pics.iter().map(Picture::to_string).collect();
    let fzf = Command::new("fzf")
        .args(["--no-sort", "--prompt", "wallpaper> "])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn();
    if let Ok(mut fzf) = fzf {
        fzf.stdin
            .take()
            .ok_or_else(|| anyhow!("no stdin for fzf"))?
            .write_all(lines.join("\n").as_bytes())?;
        let out = fzf.wait_with_output()?;
        if !out.status.success() {
            return Ok(None);
        }
        let chosen = String::from_utf8_lossy(&out.stdout);
        let chosen = chosen.trim_end_matches('\n');
        return Ok(lines
            .iter()
            .position(|l| l == chosen)
            .and_then(|i| pics.get(i)));
    }

    for (i, line) in lines.iter().enumerate() {
        println!("{:3} {line}", i + 1);
    }
    print!("wallpaper> ");
    io::stdout().flush()?;
    let mut choice = String::new();
    io::stdin().lock().read_line(&mut choice)?;
    let choice = choice.trim();
    if choice.is_empty() {
        return Ok(None);
    }
    let i: usize = choice.parse()?;
    pics.get(i.wrapping_sub(1))
        .map(Some)
        .ok_or_else(|| anyhow!("no picture {i}"))
}

#[derive(Clone, Copy, Debug, ValueEnum)]
enum Action {
    /// Set the newest picture.
    Latest,
    /// Set a random picture.
    Random,
    /// List the pictures, newest first.
    List,
    /// Choose a picture with fzf.
    Pick,
    /// Set the picture with the given id.
    Set,
    /// Switch to the next picture now.
    Next,
    /// Change the picture every --interval minutes.
    Daemon,
}

#[derive(Parser)]
#[command(about = "Set a NASA/ESA/CSA space telescope picture as the sway wallpaper.", long_about = ABOUT)]
struct Args {
    #[arg(value_enum, default_value_t = Action::Latest)]
    command: Action,
    /// Picture for `set`, e.g. webb:potm2611a.
    id: Option<String>,
    /// Only this telescope, can be repeated.
    #[arg(short, long, value_enum)]
    telescope: Vec<Telescope>,
    /// Archive pages to search per telescope.
    #[arg(short, long, default_value_t = 3)]
    pages: usize,
    /// Minutes between the pictures of the daemon.
    #[arg(short, long, default_value_t = 30)]
    interval: u64,
}

fn run_args(args: &Args) -> Result<()> {
    let store = Store::new()?;
    let telescopes = if args.telescope.is_empty() {
        Telescope::value_variants().to_vec()
    } else {
        args.telescope.clone()
    };

    match args.command {
        Action::Set => {
            let id = args
                .id
                .as_deref()
                .ok_or_else(|| anyhow!("set needs a picture id"))?;
            return apply(&store, &by_key(id)?);
        }
        Action::Next => {
            prepare_next(&store, &telescopes, args.pages)?;
            switch(&store)?;
            // Have the one after ready as well.
            return prepare_next(&store, &telescopes, args.pages);
        }
        Action::Daemon => {
            let interval = Duration::from_secs(args.interval.max(1) * 60);
            return daemon(&store, &telescopes, args.pages, interval);
        }
        _ => {}
    }

    let pics = find(&store, &telescopes, args.pages);
    let newest = pics
        .first()
        .ok_or_else(|| anyhow!("no suitable picture found, try more --pages"))?;
    match args.command {
        Action::List => {
            let mut out = io::stdout().lock();
            for pic in &pics {
                // Stop quietly when the reader is gone, e.g. `| head`.
                if writeln!(out, "{pic}").is_err() {
                    break;
                }
            }
        }
        Action::Pick => {
            if let Some(pic) = pick(&pics)? {
                apply(&store, pic)?;
            }
        }
        Action::Random => {
            let i = RandomState::new().hash_one(0u8) as usize % pics.len();
            apply(&store, pics.get(i).unwrap_or(newest))?;
        }
        _ => apply(&store, newest)?,
    }
    Ok(())
}

fn main() {
    if let Err(e) = run_args(&Args::parse()) {
        eprintln!("starscape: {e:#}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patterns_compile() {
        for p in [&EXCLUDE, &ENTRY, &SCRIPT, &TAG, &DMY, &MDY, &SIZE] {
            pattern(p).unwrap();
        }
        let mut pic = Telescope::Webb
            .archive()
            .map(|a| esa(Telescope::Webb, &a, "x"))
            .unwrap();
        let fields = HashMap::from([("Size".to_string(), "6,000 x 3,000 px".to_string())]);
        apply_fields(&mut pic, &fields);
        assert_eq!((pic.width, pic.height), (6000, 3000));
    }

    #[test]
    fn dates() {
        assert_eq!(
            parse_date("3 December 2026, 10:00"),
            Some(Date(2026, 12, 3))
        );
        assert_eq!(
            parse_date("Dec. 11, 2026, 6 p.m."),
            Some(Date(2026, 12, 11))
        );
        assert_eq!(parse_date("Sept. 2, 2025, 6 p.m."), Some(Date(2025, 9, 2)));
        assert_eq!(parse_date("May 5, 2026"), Some(Date(2026, 5, 5)));
        assert_eq!(parse_date("soon"), None);
    }

    #[test]
    fn png_size() {
        let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        png.extend(6000u32.to_be_bytes());
        png.extend(3000u32.to_be_bytes());
        assert_eq!(dimensions(&png), (6000, 3000));
    }

    #[test]
    fn jpeg_size_skips_exif() {
        let mut jpeg = vec![0xFF, 0xD8];
        // APP1 with a fake SOF inside, which must be skipped.
        jpeg.extend([
            0xFF, 0xE1, 0x00, 0x0B, 0xFF, 0xC0, 0, 0x11, 0x08, 0, 1, 0, 1,
        ]);
        jpeg.extend([0xFF, 0xC0, 0x00, 0x11, 0x08, 0x0B, 0xB8, 0x17, 0x70, 0x03]);
        jpeg.extend([0; 16]);
        assert_eq!(dimensions(&jpeg), (6000, 3000));
    }

    #[test]
    fn suitable() {
        let webb = Telescope::Webb.archive().unwrap();
        let mut pic = esa(Telescope::Webb, &webb, "x");
        (pic.width, pic.height, pic.bytes) = (6000, 3000, 10 << 20);
        assert!(pic.suitable());
        pic.title = "Carina (annotated)".into();
        assert!(!pic.suitable());
        pic.title = "x".into();
        pic.bytes = 100_000; // mostly black
        assert!(!pic.suitable());
        (pic.width, pic.height, pic.bytes) = (3000, 6000, 10 << 20);
        assert!(!pic.suitable());
    }
}
