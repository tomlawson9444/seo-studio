//! Social Media Planner: draft, preview, check, schedule and export posts for Instagram,
//! Facebook, LinkedIn, X and Google Business Profile.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug, Default, Hash)]
pub enum Platform {
    #[default]
    Instagram,
    Facebook,
    LinkedIn,
    X,
    GoogleBusiness,
}

impl Platform {
    pub const ALL: [Platform; 5] = [
        Platform::Instagram,
        Platform::Facebook,
        Platform::LinkedIn,
        Platform::X,
        Platform::GoogleBusiness,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Platform::Instagram => "Instagram",
            Platform::Facebook => "Facebook",
            Platform::LinkedIn => "LinkedIn",
            Platform::X => "X (Twitter)",
            Platform::GoogleBusiness => "Google Business",
        }
    }

    pub fn short(self) -> &'static str {
        match self {
            Platform::Instagram => "IG",
            Platform::Facebook => "FB",
            Platform::LinkedIn => "IN",
            Platform::X => "X",
            Platform::GoogleBusiness => "GBP",
        }
    }

    /// Maximum characters allowed per post.
    pub fn limit(self) -> usize {
        match self {
            Platform::Instagram => 2200,
            Platform::Facebook => 2000,
            Platform::LinkedIn => 3000,
            Platform::X => 280,
            Platform::GoogleBusiness => 1500,
        }
    }

    /// Recommended maximum hashtags for this platform.
    pub fn max_hashtags(self) -> usize {
        match self {
            Platform::Instagram => 10,
            Platform::Facebook => 4,
            Platform::LinkedIn => 5,
            Platform::X => 2,
            Platform::GoogleBusiness => 0,
        }
    }

    /// Typical strong posting time for a small business.
    pub fn best_time(self) -> &'static str {
        match self {
            Platform::Instagram => "11:00",
            Platform::Facebook => "13:00",
            Platform::LinkedIn => "09:00",
            Platform::X => "12:00",
            Platform::GoogleBusiness => "10:00",
        }
    }

    pub fn tip(self) -> &'static str {
        match self {
            Platform::Instagram => "Lead with a strong photo. Links in captions aren't clickable, so mention your bio link.",
            Platform::Facebook => "Short, friendly updates with a photo or link get the best local engagement.",
            Platform::LinkedIn => "Share behind-the-scenes stories, milestones, or useful tips in short paragraphs.",
            Platform::X => "Keep it punchy (under 280 characters). One clear point and at most 1–2 hashtags.",
            Platform::GoogleBusiness => "Shows right on Google Search and Maps. Focus on offers, news, or seasonal items; skip hashtags.",
        }
    }

    pub fn color_rgb(self) -> [u8; 3] {
        match self {
            Platform::Instagram => [214, 51, 132],
            Platform::Facebook => [24, 119, 242],
            Platform::LinkedIn => [10, 102, 194],
            Platform::X => [32, 36, 44],
            Platform::GoogleBusiness => [16, 150, 118],
        }
    }

    pub fn open_url(self) -> &'static str {
        match self {
            Platform::Instagram => "https://www.instagram.com/",
            Platform::Facebook => "https://business.facebook.com/",
            Platform::LinkedIn => "https://www.linkedin.com/feed/",
            Platform::X => "https://x.com/compose/post",
            Platform::GoogleBusiness => "https://business.google.com/",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug, Default)]
pub enum PostStatus {
    #[default]
    Draft,
    Scheduled,
    Published,
}

impl PostStatus {
    pub const ALL: [PostStatus; 3] = [PostStatus::Draft, PostStatus::Scheduled, PostStatus::Published];

    pub fn label(self) -> &'static str {
        match self {
            PostStatus::Draft => "Draft",
            PostStatus::Scheduled => "Scheduled",
            PostStatus::Published => "Published",
        }
    }
}

#[derive(Clone, Serialize, Deserialize, Default, Debug)]
#[serde(default)]
pub struct SocialPost {
    pub platform: Platform,
    /// YYYY-MM-DD
    pub date: String,
    /// HH:MM
    pub time: String,
    pub status: PostStatus,
    pub topic: String,
    pub text: String,
    /// Space-separated hashtags (e.g. "#sourdough #localbakery").
    pub hashtags: String,
    pub link: String,
    /// Optional picture path (or `sample:<name>`).
    pub image_path: String,
    pub notes: String,
}

impl SocialPost {
    /// Clean list of hashtags (each ensured to start with '#').
    pub fn tag_list(&self) -> Vec<String> {
        self.hashtags
            .split(|c: char| c.is_whitespace() || c == ',')
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .map(|t| if t.starts_with('#') { t.to_string() } else { format!("#{t}") })
            .collect()
    }

    /// Full post ready to copy and paste into the social platform.
    pub fn full_text(&self) -> String {
        let mut parts: Vec<String> = Vec::new();
        let body = self.text.trim();
        if !body.is_empty() {
            parts.push(body.to_string());
        }
        let link = self.link.trim();
        if !link.is_empty() && !matches!(self.platform, Platform::Instagram | Platform::GoogleBusiness) {
            parts.push(link.to_string());
        }
        let tags = self.tag_list();
        if !tags.is_empty() && self.platform != Platform::GoogleBusiness {
            parts.push(tags.join(" "));
        }
        parts.join("\n\n")
    }

    /// Effective character count for the platform's limit.
    pub fn char_count(&self) -> usize {
        let mut n = self.text.trim().chars().count();
        let tags = self.tag_list();
        if !tags.is_empty() && self.platform != Platform::GoogleBusiness {
            let tag_str = tags.join(" ");
            n += (if n > 0 { 2 } else { 0 }) + tag_str.chars().count();
        }
        let link = self.link.trim();
        if !link.is_empty() && !matches!(self.platform, Platform::Instagram | Platform::GoogleBusiness) {
            let link_len = if self.platform == Platform::X { 23 } else { link.chars().count() };
            n += (if n > 0 { 2 } else { 0 }) + link_len;
        }
        n
    }

    /// What stops the post (true) or would make it stronger (false).
    pub fn problems(&self, today: &str) -> Vec<(bool, String)> {
        let mut out = Vec::new();
        let body = self.text.trim();
        if body.is_empty() {
            out.push((true, "Write the post text.".into()));
        }
        let len = self.char_count();
        let max = self.platform.limit();
        if len > max {
            out.push((true, format!("Too long for {}: {len} of {max} characters.", self.platform.label())));
        }
        let tags = self.tag_list().len();
        let max_tags = self.platform.max_hashtags();
        if self.platform == Platform::GoogleBusiness && tags > 0 {
            out.push((false, "Google Business posts don't use hashtags — remove them for a cleaner update.".into()));
        } else if tags > max_tags {
            out.push((false, format!("{} hashtags — {} works better with {} or fewer.", tags, self.platform.label(), max_tags)));
        }
        if self.platform == Platform::Instagram && self.image_path.trim().is_empty() {
            out.push((false, "Instagram needs a photo or reel — pick one from your Display pictures or computer.".into()));
        }
        if self.status == PostStatus::Scheduled {
            match (crate::watch::day_number(&self.date), crate::watch::day_number(today)) {
                (None, _) => out.push((true, "Add a valid date (YYYY-MM-DD) for a scheduled post.".into())),
                (Some(d), Some(t)) if d < t => out.push((false, format!("Scheduled for {} (in the past) — mark Published or pick a new date.", self.date))),
                _ => {}
            }
        }
        if !self.link.trim().is_empty() && self.platform == Platform::Instagram {
            out.push((false, "Instagram doesn't make links in captions clickable; mention \"link in bio\" instead.".into()));
        }
        out
    }
}

#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(default)]
pub struct SocialPlan {
    pub handle: String,
    pub weekly_goal: u32,
    pub posts: Vec<SocialPost>,
}

impl Default for SocialPlan {
    fn default() -> Self {
        SocialPlan { handle: String::new(), weekly_goal: 4, posts: Vec::new() }
    }
}

impl SocialPlan {
    /// Count of scheduled posts due today or already overdue.
    pub fn due_count(&self, today: &str) -> usize {
        let Some(t) = crate::watch::day_number(today) else { return 0 };
        self.posts
            .iter()
            .filter(|p| p.status == PostStatus::Scheduled)
            .filter(|p| crate::watch::day_number(&p.date).is_some_and(|d| d <= t))
            .count()
    }

    /// Count of scheduled or published posts in the 7-day window starting `today`.
    pub fn planned_this_week(&self, today: &str) -> usize {
        let Some(t) = crate::watch::day_number(today) else { return 0 };
        self.posts
            .iter()
            .filter(|p| p.status != PostStatus::Draft)
            .filter(|p| crate::watch::day_number(&p.date).is_some_and(|d| d >= t && d < t + 7))
            .count()
    }

    /// Spreadsheet / scheduler import rows (works in Excel, Google Sheets, Buffer or Hootsuite).
    pub fn csv_rows(&self) -> Vec<Vec<String>> {
        let mut rows = vec![vec![
            "Date".into(),
            "Time".into(),
            "Platform".into(),
            "Status".into(),
            "Topic".into(),
            "Post".into(),
            "Hashtags".into(),
            "Link".into(),
            "Image".into(),
            "Notes".into(),
        ]];
        let mut sorted: Vec<&SocialPost> = self.posts.iter().collect();
        sorted.sort_by(|a, b| a.date.cmp(&b.date).then(a.time.cmp(&b.time)));
        for p in sorted {
            rows.push(vec![
                p.date.clone(),
                p.time.clone(),
                p.platform.label().into(),
                p.status.label().into(),
                p.topic.clone(),
                p.text.clone(),
                p.tag_list().join(" "),
                p.link.clone(),
                p.image_path.clone(),
                p.notes.clone(),
            ]);
        }
        rows
    }
}

/// Shifts a YYYY-MM-DD date by `offset` days.
pub fn add_days(date: &str, offset: i64) -> String {
    let base = crate::watch::day_number(date).unwrap_or(20_794);
    let (y, m, d) = crate::model::civil_from_days(base + offset);
    format!("{y:04}-{m:02}-{d:02}")
}

fn tagify(s: &str) -> String {
    let clean: String = s.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    if clean.is_empty() { String::new() } else { format!("#{}", clean.to_lowercase()) }
}

/// Writes a ready-to-edit social post and hashtags for one platform without needing an AI key.
pub fn suggest_post(platform: Platform, business: &str, topic: &str, city: &str, url: &str) -> (String, String) {
    let b = if business.trim().is_empty() { "our team" } else { business.trim() };
    let t = if topic.trim().is_empty() { "what we're making this week" } else { topic.trim() };
    let place = if city.trim().is_empty() { String::new() } else { format!(" in {}", city.trim()) };
    let t_tag = tagify(t);
    let c_tag = tagify(city);
    let b_tag = tagify(b);
    let mut tags: Vec<String> = [t_tag, c_tag, b_tag].into_iter().filter(|x| !x.is_empty()).collect();
    tags.dedup();
    tags.truncate(platform.max_hashtags());

    let body = match platform {
        Platform::Instagram => format!(
            "Fresh focus this week: {t}.\n\nMade with care by {b}{place}. Tap the link in our bio to see more or get in touch today."
        ),
        Platform::Facebook => format!(
            "Looking for {t}{place}? We'd love to help at {b}. Drop us a message or visit our website for all the details."
        ),
        Platform::LinkedIn => format!(
            "A quick look at how we approach {t} at {b}{place}.\n\nWe hear the same question from customers every week, so we put together our best tips and options on the site. Have a read and let us know what you think."
        ),
        Platform::X => {
            let base = format!("{t} from {b}{place} — see the latest details here:");
            let max_body = 240usize.saturating_sub(tags.join(" ").chars().count() + if url.is_empty() { 0 } else { 25 });
            base.chars().take(max_body.max(60)).collect()
        }
        Platform::GoogleBusiness => format!(
            "{} — now available at {b}{place}. Visit our website or pop in to find out more.",
            crate::adplan::title_case(t)
        ),
    };
    let hash_str = if platform == Platform::GoogleBusiness { String::new() } else { tags.join(" ") };
    (body, hash_str)
}

/// Creates a balanced 5-post week across platforms from the project's top topics.
pub fn suggest_week(business: &str, topics: &[String], city: &str, url: &str, start_date: &str, default_image: &str) -> Vec<SocialPost> {
    let slots: [(Platform, i64); 5] = [
        (Platform::Instagram, 0),
        (Platform::Facebook, 1),
        (Platform::GoogleBusiness, 2),
        (Platform::LinkedIn, 4),
        (Platform::X, 6),
    ];
    slots
        .into_iter()
        .enumerate()
        .map(|(i, (platform, offset))| {
            let topic = topics
                .get(i % topics.len().max(1))
                .cloned()
                .unwrap_or_else(|| "our latest update".into());
            let (text, hashtags) = suggest_post(platform, business, &topic, city, url);
            SocialPost {
                platform,
                date: add_days(start_date, offset),
                time: platform.best_time().into(),
                status: PostStatus::Draft,
                topic,
                text,
                hashtags,
                link: if platform == Platform::Instagram { String::new() } else { url.into() },
                image_path: if matches!(platform, Platform::Instagram | Platform::Facebook | Platform::GoogleBusiness) {
                    default_image.into()
                } else {
                    String::new()
                },
                notes: String::new(),
            }
        })
        .collect()
}

/// Sample content calendar for the demo bakery project.
pub fn sample() -> SocialPlan {
    let today = crate::model::today();
    SocialPlan {
        handle: "@examplebakery".into(),
        weekly_goal: 4,
        posts: vec![
            SocialPost {
                platform: Platform::Instagram,
                date: today.clone(),
                time: "11:00".into(),
                status: PostStatus::Scheduled,
                topic: "sourdough bread recipe".into(),
                text: "Just out of the oven: 24-hour slow-proved sourdough with a blistered crust and soft crumb.\n\nWe've shared our home baker's guide on the website — link in bio.".into(),
                hashtags: "#sourdough #springfieldbakery #realbread #artisanbaking".into(),
                link: String::new(),
                image_path: "sample:square".into(),
                notes: "Photo of sliced country loaf on wooden board".into(),
            },
            SocialPost {
                platform: Platform::GoogleBusiness,
                date: add_days(&today, 1),
                time: "10:00".into(),
                status: PostStatus::Scheduled,
                topic: "birthday cake delivery".into(),
                text: "Weekend celebration cakes: order by Thursday noon for Saturday collection or local Springfield delivery. Chocolate, lemon elderflower and gluten-free sponges available.".into(),
                hashtags: String::new(),
                link: "https://example-bakery.test/order".into(),
                image_path: "sample:wide".into(),
                notes: "Use the Order Online button on Google Business".into(),
            },
            SocialPost {
                platform: Platform::Facebook,
                date: add_days(&today, 2),
                time: "13:00".into(),
                status: PostStatus::Scheduled,
                topic: "how to make croissants".into(),
                text: "Ever wondered why proper croissants take three days to make? We wrote up our step-by-step butter lamination guide for anyone trying them at home this weekend.".into(),
                hashtags: "#croissants #springfield #localbakery".into(),
                link: "https://example-bakery.test/guides/croissants".into(),
                image_path: "sample:wide".into(),
                notes: String::new(),
            },
            SocialPost {
                platform: Platform::LinkedIn,
                date: add_days(&today, 4),
                time: "09:00".into(),
                status: PostStatus::Draft,
                topic: "gluten free cake".into(),
                text: "Hosting a team breakfast or office celebration in Springfield?\n\nWe now bake dedicated gluten-free celebration cakes and pastry boxes to order with local morning delivery.".into(),
                hashtags: "#springfieldbusiness #catering #localfood".into(),
                link: "https://example-bakery.test/cakes/gluten-free".into(),
                image_path: String::new(),
                notes: "Tag local coworking spaces if relevant".into(),
            },
            SocialPost {
                platform: Platform::X,
                date: add_days(&today, -2),
                time: "12:00".into(),
                status: PostStatus::Published,
                topic: "rye bread benefits".into(),
                text: "Why dark rye stays fresh for days and keeps you full all morning — quick read from our bakehouse blog:".into(),
                hashtags: "#ryebread #bakery".into(),
                link: "https://example-bakery.test/blog/rye".into(),
                image_path: String::new(),
                notes: String::new(),
            },
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_limits_and_exports_schedule() {
        let plan = sample();
        assert_eq!(plan.posts.len(), 5);
        assert!(plan.due_count(&crate::model::today()) >= 1);
        assert!(plan.planned_this_week(&crate::model::today()) >= 2);
        for p in &plan.posts {
            assert!(!p.problems(&crate::model::today()).iter().any(|(hard, _)| *hard), "{:?}", p.problems(&crate::model::today()));
        }
        let mut long_x = SocialPost { platform: Platform::X, text: "a".repeat(290), ..Default::default() };
        assert!(long_x.problems("2026-12-07").iter().any(|(hard, t)| *hard && t.contains("Too long")));
        long_x.text = "Short update".into();
        long_x.hashtags = "#one #two #three".into();
        assert!(long_x.problems("2026-12-07").iter().any(|(hard, t)| !*hard && t.contains("hashtags")));
        let week = suggest_week("Example Bakery", &["sourdough".into(), "cakes".into()], "Springfield", "https://example-bakery.test/", "2026-12-07", "sample:wide");
        assert_eq!(week.len(), 5);
        assert_eq!(week[1].date, "2026-12-08");
        let rows = plan.csv_rows();
        assert_eq!(rows.len(), 6);
        assert_eq!(rows[0][0], "Date");
    }
}
