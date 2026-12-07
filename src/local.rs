//! Local SEO: the business's name, address and phone checked against what the website shows
//! (pages and LocalBusiness markup), a checklist of the map and review sites to be listed on,
//! and ready-made markup for the site.

use scraper::{Html, Selector};
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex};

#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Business {
    pub name: String,
    pub street: String,
    pub city: String,
    pub postcode: String,
    pub country: String,
    pub phone: String,
    /// A schema.org type such as Bakery, Restaurant, Dentist; LocalBusiness when unsure.
    pub category: String,
    /// One line per rule, like "Mo-Fr 08:00-18:00".
    pub hours: String,
    /// Listings the person has confirmed (by name).
    pub listings_done: Vec<String>,
    pub last_check: Option<LocalCheck>,
}

impl Business {
    pub fn is_empty(&self) -> bool {
        self.name.trim().is_empty() && self.phone.trim().is_empty() && self.postcode.trim().is_empty()
    }
    pub fn search_text(&self) -> String {
        [self.name.trim(), self.postcode.trim(), self.city.trim()].iter().filter(|s| !s.is_empty()).copied().collect::<Vec<_>>().join(" ")
    }
}

#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct PageCheck {
    pub url: String,
    pub status: u16,
    pub has_name: bool,
    pub has_phone: bool,
    pub has_postcode: bool,
    /// Phone numbers on the page that aren't the business's number.
    pub other_phones: Vec<String>,
    pub tel_link: bool,
    pub map: bool,
    pub schema: bool,
}

#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct SchemaFound {
    pub kind: String,
    pub name: String,
    pub phone: String,
    pub postcode: String,
    pub hours: bool,
    pub geo: bool,
}

#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct LocalCheck {
    pub date: String,
    pub pages: Vec<PageCheck>,
    pub schema: Option<SchemaFound>,
    /// (1 = must fix, 2 = should fix, 3 = good, message)
    pub findings: Vec<(u8, String)>,
    pub score: u32,
}

/// The last nine digits, enough to compare numbers written with or without a country code.
pub fn phone_key(s: &str) -> String {
    let d: String = s.chars().filter(|c| c.is_ascii_digit()).collect();
    d[d.len().saturating_sub(9)..].to_string()
}

fn squash(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(|c| c.to_lowercase()).collect()
}

/// Phone-like numbers in text: runs of 9–15 digits with the usual separators.
pub fn find_phones(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c.is_ascii_digit() || (c == '+' && chars.get(i + 1).is_some_and(|n| n.is_ascii_digit())) || (c == '(' && chars.get(i + 1).is_some_and(|n| n.is_ascii_digit())) {
            let start = i;
            let mut digits = 0;
            let mut j = i;
            while j < chars.len() && (chars[j].is_ascii_digit() || " -.()+".contains(chars[j])) {
                if chars[j].is_ascii_digit() {
                    digits += 1;
                }
                // Two spaces or a separator run end a number.
                if j > start && chars[j] == ' ' && chars.get(j + 1).is_some_and(|n| !n.is_ascii_digit() && *n != '(') {
                    break;
                }
                j += 1;
            }
            let raw: String = chars[start..j].iter().collect::<String>().trim().to_string();
            let before_ok = start == 0 || !chars[start - 1].is_alphanumeric();
            // Dates and prices use few separators in the same way; require a typical phone shape.
            if before_ok && (9..=15).contains(&digits) && !raw.contains("..") && raw.chars().filter(|c| *c == '.').count() != 2 {
                if !out.iter().any(|o| phone_key(o) == phone_key(&raw)) {
                    out.push(raw);
                }
            }
            i = j.max(i + 1);
        } else {
            i += 1;
        }
    }
    out
}

const LOCAL_TYPES: &[&str] = &[
    "localbusiness", "bakery", "restaurant", "cafeorcoffeeshop", "store", "dentist", "physician", "medicalbusiness", "legalservice", "attorney",
    "homeandconstructionbusiness", "plumber", "electrician", "autorepair", "hairsalon", "beautysalon", "healthandbeautybusiness", "foodestablishment",
    "lodgingbusiness", "hotel", "realestateagent", "professionalservice", "accountingservice", "financialservice", "sportsactivitylocation",
    "entertainmentbusiness", "childcare", "veterinarycare", "travelagency", "automotivebusiness", "clothingstore", "barorpub", "gym", "exercisegym",
];

fn find_schema(v: &serde_json::Value, out: &mut Option<SchemaFound>) {
    match v {
        serde_json::Value::Array(a) => a.iter().for_each(|x| find_schema(x, out)),
        serde_json::Value::Object(o) => {
            let types: Vec<String> = match o.get("@type") {
                Some(serde_json::Value::String(s)) => vec![s.clone()],
                Some(serde_json::Value::Array(a)) => a.iter().filter_map(|x| x.as_str().map(String::from)).collect(),
                _ => vec![],
            };
            if out.is_none() && types.iter().any(|t| LOCAL_TYPES.contains(&t.to_lowercase().as_str()) || t.to_lowercase().ends_with("store")) {
                let s = |k: &str| o.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
                let postcode = match o.get("address") {
                    Some(serde_json::Value::Object(a)) => a.get("postalCode").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                    Some(serde_json::Value::String(a)) => a.clone(),
                    _ => String::new(),
                };
                *out = Some(SchemaFound {
                    kind: types.join(", "),
                    name: s("name"),
                    phone: s("telephone"),
                    postcode,
                    hours: o.contains_key("openingHours") || o.contains_key("openingHoursSpecification"),
                    geo: o.contains_key("geo"),
                });
            }
            for x in o.values() {
                find_schema(x, out);
            }
        }
        _ => {}
    }
}

fn sel(s: &str) -> Selector {
    Selector::parse(s).expect("valid selector")
}

/// Reads one page and checks it against the business details.
pub fn check_page(url: &str, status: u16, html: &str, b: &Business, schema: &mut Option<SchemaFound>) -> PageCheck {
    let doc = Html::parse_document(html);
    // Visible text only (not scripts or styles).
    let body = doc
        .root_element()
        .descendants()
        .filter_map(|n| {
            let t = n.value().as_text()?;
            let hidden = n.parent().and_then(|p| p.value().as_element().map(|e| matches!(e.name(), "script" | "style" | "noscript" | "template"))).unwrap_or(false);
            (!hidden).then(|| t.to_string())
        })
        .collect::<Vec<_>>()
        .join(" ");
    let lower = body.to_lowercase();
    let phones = find_phones(&body);
    let key = phone_key(&b.phone);
    let tel: Vec<String> = doc.select(&sel("a[href^='tel:']")).filter_map(|a| a.value().attr("href").map(|h| h.trim_start_matches("tel:").to_string())).collect();
    let has_phone = !key.is_empty() && (phones.iter().any(|p| phone_key(p) == key) || tel.iter().any(|p| phone_key(p) == key));
    let mut other_phones: Vec<String> = phones.into_iter().chain(tel.iter().cloned()).filter(|p| phone_key(p) != key).collect();
    other_phones.dedup_by(|a, b| phone_key(a) == phone_key(b));
    let map = doc.select(&sel("iframe[src], a[href]")).any(|e| {
        let v = e.value().attr("src").or(e.value().attr("href")).unwrap_or("").to_lowercase();
        v.contains("google.com/maps") || v.contains("maps.google.") || v.contains("maps.app.goo.gl") || v.contains("goo.gl/maps") || v.contains("maps.apple.com") || v.contains("bing.com/maps") || v.contains("openstreetmap.org")
    });
    let mut page_schema = None;
    for s in doc.select(&sel("script[type='application/ld+json']")) {
        let text: String = s.text().collect();
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(text.trim()) {
            find_schema(&v, &mut page_schema);
        }
    }
    let found = page_schema.is_some();
    if schema.is_none() {
        *schema = page_schema;
    }
    PageCheck {
        url: url.into(),
        status,
        has_name: !b.name.trim().is_empty() && lower.contains(&b.name.trim().to_lowercase()),
        has_phone,
        has_postcode: !b.postcode.trim().is_empty() && squash(&body).contains(&squash(&b.postcode)),
        other_phones: other_phones.into_iter().take(5).collect(),
        tel_link: !tel.is_empty(),
        map,
        schema: found,
    }
}

/// Turns the page checks into findings and a score.
pub fn conclude(b: &Business, pages: Vec<PageCheck>, schema: Option<SchemaFound>) -> LocalCheck {
    let mut f: Vec<(u8, String)> = Vec::new();
    let mut score: i32 = 100;
    let ok_pages: Vec<&PageCheck> = pages.iter().filter(|p| (200..400).contains(&p.status)).collect();
    if ok_pages.is_empty() {
        return LocalCheck { date: crate::model::today(), pages, schema, findings: vec![(1, "The website couldn't be read, so nothing could be checked.".into())], score: 0 };
    }
    let home = ok_pages[0];
    let any = |pred: &dyn Fn(&PageCheck) -> bool| ok_pages.iter().any(|p| pred(p));
    if !b.name.trim().is_empty() && !home.has_name {
        score -= 10;
        f.push((2, format!("The home page doesn't mention \u{201c}{}\u{201d} by that exact name. Use the same name as on your map listings.", b.name.trim())));
    }
    if !b.phone.trim().is_empty() {
        if !any(&|p| p.has_phone) {
            score -= 20;
            f.push((1, format!("Your phone number ({}) isn't on any page checked. Put it in the footer of every page.", b.phone.trim())));
        } else if !home.has_phone {
            score -= 5;
            f.push((2, "Your phone number isn't on the home page. A footer with name, address and phone works well.".into()));
        } else {
            f.push((3, "Your phone number is on the site.".into()));
        }
    }
    let mut others: Vec<String> = Vec::new();
    for p in &ok_pages {
        for o in &p.other_phones {
            if !others.iter().any(|x| phone_key(x) == phone_key(o)) {
                others.push(o.clone());
            }
        }
    }
    if !others.is_empty() && !b.phone.trim().is_empty() {
        score -= 10;
        f.push((2, format!("Other phone numbers also appear: {}. If they're old or for the same place, use one number everywhere so maps and directories agree.", others.iter().take(3).cloned().collect::<Vec<_>>().join(", "))));
    }
    if !b.postcode.trim().is_empty() {
        if !any(&|p| p.has_postcode) {
            score -= 15;
            f.push((1, "Your address (postcode) isn't on any page checked. Show it on the contact page and in the footer.".into()));
        } else {
            f.push((3, "Your address is on the site.".into()));
        }
    }
    if !any(&|p| p.tel_link) {
        score -= 5;
        f.push((2, "The phone number isn't tappable on phones. Link it as tel:.".into()));
    }
    if !any(&|p| p.map) {
        score -= 5;
        f.push((2, "No map or directions link found. Add a map to the contact page.".into()));
    }
    match &schema {
        None => {
            score -= 20;
            f.push((1, "No LocalBusiness markup found. Search engines read it for your map listing; copy the ready-made markup below into your site.".into()));
        }
        Some(s) => {
            f.push((3, format!("LocalBusiness markup found ({}).", s.kind)));
            if !b.phone.trim().is_empty() && !s.phone.is_empty() && phone_key(&s.phone) != phone_key(&b.phone) {
                score -= 10;
                f.push((1, format!("The markup's phone ({}) differs from yours ({}).", s.phone, b.phone.trim())));
            }
            if !b.postcode.trim().is_empty() && !s.postcode.is_empty() && squash(&s.postcode) != squash(&b.postcode) && !squash(&s.postcode).contains(&squash(&b.postcode)) {
                score -= 10;
                f.push((1, format!("The markup's postcode ({}) differs from yours ({}).", s.postcode, b.postcode.trim())));
            }
            if !s.hours {
                score -= 5;
                f.push((2, "The markup has no opening hours.".into()));
            }
            if !s.geo {
                score -= 3;
                f.push((2, "The markup has no map position (geo).".into()));
            }
        }
    }
    f.sort_by_key(|x| x.0);
    LocalCheck { date: crate::model::today(), pages, schema, findings: f, score: score.clamp(0, 100) as u32 }
}

pub type Slot = Arc<Mutex<Option<LocalCheck>>>;

/// Reads the home page and up to five contact/about pages on a worker thread.
pub fn start(domain: String, b: Business, ua: String, ctx: eframe::egui::Context) -> Slot {
    let slot: Slot = Arc::new(Mutex::new(None));
    let out = slot.clone();
    std::thread::spawn(move || {
        let agent = crate::audit::agent(&ua);
        let Some(root) = crate::audit::normalize_start(&domain) else {
            *out.lock().unwrap() = Some(conclude(&b, vec![], None));
            ctx.request_repaint();
            return;
        };
        let mut schema = None;
        let mut pages = Vec::new();
        let home = crate::audit::fetch(&agent, root.as_str());
        let base = url::Url::parse(&home.final_url).unwrap_or(root.clone());
        let mut more: Vec<String> = Vec::new();
        {
            let doc = Html::parse_document(&home.body);
            for a in doc.select(&sel("a[href]")) {
                let href = a.value().attr("href").unwrap_or("");
                let text = a.text().collect::<String>().to_lowercase();
                let Ok(u) = base.join(href) else { continue };
                if u.host_str() != base.host_str() {
                    continue;
                }
                let path = u.path().to_lowercase();
                let wanted = ["contact", "about", "find-us", "findus", "location", "visit", "where", "store-info", "opening"];
                if wanted.iter().any(|w| path.contains(w) || text.contains(w)) {
                    let mut u = u;
                    u.set_fragment(None);
                    let s = u.to_string();
                    if s != base.as_str() && !more.contains(&s) {
                        more.push(s);
                    }
                }
            }
        }
        pages.push(check_page(&home.final_url, home.status, &home.body, &b, &mut schema));
        for u in more.into_iter().take(5) {
            let f = crate::audit::fetch(&agent, &u);
            pages.push(check_page(&u, f.status, &f.body, &b, &mut schema));
        }
        *out.lock().unwrap() = Some(conclude(&b, pages, schema));
        ctx.request_repaint();
    });
    slot
}

/// LocalBusiness markup for the site, from the details given.
pub fn markup(b: &Business, domain: &str) -> String {
    let mut v = serde_json::json!({
        "@context": "https://schema.org",
        "@type": if b.category.trim().is_empty() { "LocalBusiness" } else { b.category.trim() },
        "name": b.name.trim(),
        "url": format!("https://{}/", domain.trim().trim_start_matches("https://").trim_start_matches("http://").trim_end_matches('/')),
    });
    if !b.phone.trim().is_empty() {
        v["telephone"] = b.phone.trim().into();
    }
    if !(b.street.trim().is_empty() && b.city.trim().is_empty() && b.postcode.trim().is_empty()) {
        let mut a = serde_json::json!({ "@type": "PostalAddress" });
        for (k, val) in [("streetAddress", &b.street), ("addressLocality", &b.city), ("postalCode", &b.postcode), ("addressCountry", &b.country)] {
            if !val.trim().is_empty() {
                a[k] = val.trim().into();
            }
        }
        v["address"] = a;
    }
    let hours: Vec<&str> = b.hours.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    if !hours.is_empty() {
        v["openingHours"] = hours.into();
    }
    format!("<script type=\"application/ld+json\">\n{}\n</script>", serde_json::to_string_pretty(&v).unwrap_or_default())
}

/// Where to be listed: (name, what it's for, where to claim it, a search to see if you're there).
pub fn listings(b: &Business) -> Vec<(&'static str, &'static str, &'static str, String)> {
    let q: String = url::form_urlencoded::byte_serialize(b.search_text().as_bytes()).collect();
    let name: String = url::form_urlencoded::byte_serialize(b.name.trim().as_bytes()).collect();
    let place: String = url::form_urlencoded::byte_serialize(if b.postcode.trim().is_empty() { b.city.trim() } else { b.postcode.trim() }.as_bytes()).collect();
    vec![
        ("Google Business Profile", "Google Maps and the map box in Google results", "https://business.google.com/", format!("https://www.google.com/maps/search/{q}")),
        ("Bing Places", "Bing Maps and Bing results", "https://www.bingplaces.com/", format!("https://www.bing.com/maps?q={q}")),
        ("Apple Business Connect", "Apple Maps and Siri on iPhones", "https://businessconnect.apple.com/", format!("https://maps.apple.com/?q={q}")),
        ("Facebook page", "Local searches and reviews on Facebook", "https://www.facebook.com/pages/create", format!("https://www.facebook.com/search/pages?q={name}")),
        ("Yelp", "Reviews; also feeds some map apps", "https://biz.yelp.com/", format!("https://www.yelp.com/search?find_desc={name}&find_loc={place}")),
        ("Trustpilot", "Reviews that show up in search results", "https://business.trustpilot.com/", format!("https://www.trustpilot.com/search?query={name}")),
        ("Tripadvisor", "Food, drink, travel and things to do", "https://www.tripadvisor.com/Owners", format!("https://www.tripadvisor.com/Search?q={q}")),
        ("Nextdoor", "Neighbourhood recommendations", "https://business.nextdoor.com/", format!("https://nextdoor.com/search/?query={name}")),
    ]
}

/// Details and a past check for the demo project.
pub fn sample() -> Business {
    let b = Business {
        name: "Example Bakery".into(),
        street: "12 Mill Lane".into(),
        city: "Springfield".into(),
        postcode: "SP1 2AB".into(),
        country: "GB".into(),
        phone: "01234 567890".into(),
        category: "Bakery".into(),
        hours: "Mo-Sa 07:30-17:00\nSu 08:00-13:00".into(),
        listings_done: vec!["Google Business Profile".into(), "Facebook page".into()],
        last_check: None,
    };
    let pages = vec![
        PageCheck { url: "https://example-bakery.test/".into(), status: 200, has_name: true, has_phone: true, has_postcode: false, other_phones: vec![], tel_link: false, map: false, schema: true },
        PageCheck { url: "https://example-bakery.test/contact".into(), status: 200, has_name: true, has_phone: true, has_postcode: true, other_phones: vec!["01234 765432".into()], tel_link: true, map: true, schema: false },
        PageCheck { url: "https://example-bakery.test/about".into(), status: 200, has_name: true, has_phone: false, has_postcode: false, other_phones: vec![], tel_link: false, map: false, schema: false },
    ];
    let schema = SchemaFound { kind: "Bakery".into(), name: "Example Bakery".into(), phone: "01234 567890".into(), postcode: "SP1 2AB".into(), hours: false, geo: false };
    let check = conclude(&b, pages, Some(schema));
    Business { last_check: Some(check), ..b }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_a_page() {
        assert_eq!(phone_key("+44 1234 567890"), phone_key("01234 567890"));
        let p = find_phones("Call 01234 567890 or +44 (0)1234 765432. Open 2026-12-07, £12.50.");
        assert_eq!(p.len(), 2, "{p:?}");
        let b = sample();
        let html = r#"<html><body><footer>Example Bakery, 12 Mill Lane, SP1 2AB. Tel <a href="tel:+441234567890">01234 567890</a></footer>
        <script type="application/ld+json">{"@context":"https://schema.org","@graph":[{"@type":"Bakery","name":"Example Bakery","telephone":"01234 000000","address":{"@type":"PostalAddress","postalCode":"SP1 2AB"}}]}</script></body></html>"#;
        let mut schema = None;
        let pc = check_page("https://x.test/", 200, html, &b, &mut schema);
        assert!(pc.has_name && pc.has_phone && pc.has_postcode && pc.tel_link && pc.schema && !pc.map, "{:?}", pc.other_phones);
        let s = schema.clone().unwrap();
        assert_eq!((s.kind.as_str(), s.postcode.as_str()), ("Bakery", "SP1 2AB"));
        let c = conclude(&b, vec![pc], schema);
        assert!(c.findings.iter().any(|f| f.0 == 1 && f.1.contains("markup's phone")));
        assert!(markup(&b, "example-bakery.test").contains("\"postalCode\": \"SP1 2AB\""));
        assert_eq!(listings(&b).len(), 8);
    }
}
