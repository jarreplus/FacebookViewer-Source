use std::sync::OnceLock;
#[derive(Default, Clone, Copy, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    Ko,
    En,
    #[serde(rename = "zh-Hans")]
    Zh,
    Ja,
    #[default]
    #[serde(other)]
    System,
}
pub const OPTIONS: [(Language, &str); 5] = [
    (Language::System, "Windows default"),
    (Language::Ko, "한국어"),
    (Language::En, "English"),
    (Language::Zh, "简体中文"),
    (Language::Ja, "日本語"),
];
#[link(name = "kernel32")]
extern "system" {
    fn GetUserDefaultUILanguage() -> u16;
}
static LANGUAGE: OnceLock<usize> = OnceLock::new();
fn system() -> usize {
    match unsafe { GetUserDefaultUILanguage() } & 0x3ff {
        0x12 => 0,
        0x04 => 2,
        0x11 => 3,
        _ => 1,
    }
}
pub fn init(language: Language) {
    let _ = LANGUAGE.set(match language {
        Language::System => system(),
        Language::Ko => 0,
        Language::En => 1,
        Language::Zh => 2,
        Language::Ja => 3,
    });
}
pub fn index() -> usize {
    LANGUAGE.get().copied().unwrap_or_else(system)
}
// Facebook can mix English month names and AM/PM with Korean date suffixes.
// Only format timestamp fields for display. Keep the original for sorting and deduplication.
pub fn timestamp(raw: &str) -> std::borrow::Cow<'_, str> {
    if index() != 0 || !raw.bytes().any(|b| b.is_ascii_alphabetic()) {
        return raw.into();
    }
    const MONTHS: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    let mut words: Vec<_> = raw.split_whitespace().collect();
    let month_label;
    let day_label;
    let year_label;
    for i in 0..words.len().saturating_sub(1) {
        let name = words[i].trim_end_matches('.');
        let Some(month) = MONTHS
            .iter()
            .position(|m| name.eq_ignore_ascii_case(m) || name.eq_ignore_ascii_case(&m[..3]))
        else {
            continue;
        };
        let Ok(day @ 1..=31) = words[i + 1]
            .trim_end_matches(',')
            .trim_end_matches('일')
            .parse::<u8>()
        else {
            continue;
        };
        month_label = format!("{}월", month + 1);
        day_label = format!("{day}일");
        words[i] = &month_label;
        words[i + 1] = &day_label;
        if let Some(year @ 1000..=9999) = words.get(i + 2).and_then(|s| s.parse::<u16>().ok()) {
            year_label = format!("{year}년");
            words[i + 2] = &year_label;
            words[i..=i + 2].rotate_right(1);
        }
        break;
    }
    for i in 0..words.len() {
        words[i] = match words[i] {
            "AM" | "am" => "오전",
            "PM" | "pm" => "오후",
            "Yesterday" => "어제",
            "Today" => "오늘",
            _ => continue,
        };
        if i > 0 && words[i - 1].contains(':') && matches!(words[i], "오전" | "오후") {
            words.swap(i - 1, i);
        }
    }
    if !words
        .iter()
        .any(|w| w.ends_with('월') || matches!(*w, "오전" | "오후" | "어제" | "오늘"))
    {
        return raw.into();
    }
    words.retain(|w| *w != "at");
    words.join(" ").into()
}

pub fn help_text() -> &'static str {
    [
        include_str!("help.txt"),
        include_str!("../locales/help.en.txt"),
        include_str!("../locales/help.zh-Hans.txt"),
        include_str!("../locales/help.ja.txt"),
    ][index()]
}
include!(concat!(env!("OUT_DIR"), "/messages.rs"));
pub fn reaction(s: &str) -> &str {
    match s {
        "좋아요" => like(),
        "최고예요" => love(),
        "힘내요" => care(),
        "웃겨요" => haha(),
        "멋져요" => wow(),
        "슬퍼요" => sad(),
        "화나요" => angry(),
        "공감 중" => reacted_label(),
        _ => s,
    }
}

pub fn script(source: &str) -> String {
    let locale = ["ko", "en", "zh-Hans", "ja"][index()];
    let labels = serde_json::json!({"locale":locale,"memory":memories(),"photo":photo_label(),"video":video_label(),"missing":text_unavailable(),"unknown":unknown_author(),"attachment":attachment_hint(),"page":page_label(),"group":group_label(),"friend":friend_label(),"all":all_reactions()});
    if source.contains("viewerReactions") {
        format!(
            "((viewerLabels,viewerReactions)=>({source}))({labels},{})",
            include_str!("reactions.js")
        )
    } else {
        format!("((viewerLabels)=>({source}))({labels})")
    }
}
