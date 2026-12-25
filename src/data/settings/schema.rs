//! Zen Management 照著改設定的兩份檔，跟 Zen 一起裝在 `.adds/zen/`（格式見 `docs/formats.md`）：
//! - `settings-schema.toml`：每個鍵的型別、範圍與預設。由 [`KEYS`] 與 `Settings::default()` 產生，測試比對。
//! - `settings-layout.toml`：設定頁的區塊、文字與控制項。手寫，測試檢查跟 schema、Zen 畫面上的選項一致。
//!
//! 加設定時在 `Settings` 加欄位、在 [`KEYS`] 加一行、在 layout 放一項；型別是這裡已有的就不必更新 Zen Management。

use std::collections::BTreeSet;

use toml::{Table, Value};

use super::{
    FONT_SIZES, LINE_HEIGHTS, MARGINS, MAX_TABS, PARAGRAPH_SPACINGS, PEN_WIDTHS, REFRESH_EVERY, Settings, TABS,
};

const SCHEMA: &str = include_str!("../../../packaging/kobo/settings-schema.toml");
const LAYOUT: &str = include_str!("../../../packaging/kobo/settings-layout.toml");

/// 值的型別與範圍（Zen Management 照這個檢查；Zen 讀到型別不對的檔會整個改用預設值）
#[derive(Debug, Clone, Copy)]
enum Kind {
    Float {
        min: f64,
        max: f64,
    },
    Integer {
        min: i64,
        max: i64,
    },
    Bool,
    Choice(&'static [&'static str]),
    Text,
    /// 依序挑幾個、不重複，存成陣列
    List {
        choices: &'static [&'static str],
        max_items: usize,
    },
}

const VIEWS: [&str; 2] = ["library", "setlist"];
const SORT_BY: [&str; 4] = ["recent", "added", "file", "field"];

/// Zen 自己管的表格：Zen Management 不列、不改，也不算不認得
const MANAGED: [&str; 1] = ["filter"];

/// 認得的鍵（以「.」分隔表格），Zen Management 依這個順序列出
const KEYS: [(&str, Kind); 22] = [
    ("font-size", Kind::Float { min: 16.0, max: 160.0 }),
    ("line-height", Kind::Float { min: 1.0, max: 3.0 }),
    ("paragraph-spacing", Kind::Float { min: 0.0, max: 3.0 }),
    ("vertical", Kind::Bool),
    ("margin", Kind::Integer { min: 0, max: 400 }),
    ("pen-width", Kind::Float { min: 0.5, max: 30.0 }),
    ("full-refresh-every", Kind::Integer { min: 0, max: 100 }),
    ("mono-text", Kind::Bool),
    ("rotation", Kind::Integer { min: 0, max: 3 }),
    ("sleep-after", Kind::Integer { min: 0, max: 1440 }),
    ("power-off-after", Kind::Integer { min: 0, max: 720 }),
    ("power-saving", Kind::Bool),
    ("light-off-after", Kind::Integer { min: 0, max: 1440 }),
    ("standby-after", Kind::Integer { min: 0, max: 60 }),
    ("tabs", Kind::List { choices: &TABS, max_items: MAX_TABS }),
    ("light.on", Kind::Bool),
    ("light.brightness", Kind::Integer { min: 0, max: 100 }),
    ("light.warmth", Kind::Integer { min: 0, max: 10 }),
    ("view", Kind::Choice(&VIEWS)),
    ("sort.by", Kind::Choice(&SORT_BY)),
    ("sort.field", Kind::Text),
    ("sort.descending", Kind::Bool),
];

fn lookup<'a>(table: &'a Table, name: &str) -> Option<&'a Value> {
    let mut parts = name.split('.');
    let first = table.get(parts.next()?)?;
    parts.try_fold(first, |value, part| value.as_table()?.get(part))
}

/// 小數照 f32 的寫法（`1.6` 而不是 `1.600000023841858`）
fn float(value: f64) -> String {
    #[expect(clippy::as_conversions, clippy::cast_possible_truncation, reason = "設定裡的小數本來就是 f32")]
    let narrow = value as f32;
    format!("{narrow:?}")
}

fn quoted(names: &[&str]) -> String {
    names.iter().map(|name| format!("\"{name}\"")).collect::<Vec<_>>().join(", ")
}

/// 一個鍵在 `settings-schema.toml` 裡的寫法
fn entry(name: &str, kind: Kind, default: &Value) -> String {
    let body = match kind {
        Kind::Float { min, max } => {
            let default = float(default.as_float().unwrap());
            format!("type = \"float\"\nmin = {}\nmax = {}\ndefault = {default}", float(min), float(max))
        }
        Kind::Integer { min, max } => format!("type = \"integer\"\nmin = {min}\nmax = {max}\ndefault = {default}"),
        Kind::Bool => format!("type = \"bool\"\ndefault = {default}"),
        Kind::Choice(choices) => format!("type = \"choice\"\nchoices = [{}]\ndefault = {default}", quoted(choices)),
        Kind::Text => format!("type = \"text\"\ndefault = {default}"),
        Kind::List { choices, max_items } => {
            format!("type = \"list\"\nchoices = [{}]\nmax-items = {max_items}\ndefault = {default}", quoted(choices))
        }
    };
    format!("\n[[key]]\nname = \"{name}\"\n{body}\n")
}

/// 產生 `settings-schema.toml`
fn schema_file() -> String {
    let defaults = Table::try_from(Settings::default()).unwrap();
    let entries: String = KEYS
        .iter()
        .map(|(name, kind)| {
            entry(name, *kind, lookup(&defaults, name).unwrap_or_else(|| panic!("Settings 沒有 {name}")))
        })
        .collect();
    format!(
        "# 每個設定的型別、範圍與預設，由 Zen 的 src/data/settings/schema.rs 產生（測試會比對）。格式見 docs/formats.md。\n\
         # Zen Management 照這份檢查與列出設定；不認得的 type 只列出、不改。\n\
         version = 1\nmanaged = [{}]\n{entries}",
        quoted(&MANAGED)
    )
}

/// 設定檔裡每個值的鍵（表格展開一層），Zen 自己管的表格除外
fn leaves(table: &Table) -> BTreeSet<String> {
    table
        .iter()
        .filter(|(name, _)| !MANAGED.contains(&name.as_str()))
        .flat_map(|(name, value)| {
            value.as_table().map_or_else(
                || vec![name.clone()],
                |inner| inner.keys().map(|child| format!("{name}.{child}")).collect(),
            )
        })
        .collect()
}

/// 這個值合乎型別與範圍
fn fits(kind: Kind, value: &Value) -> bool {
    match (kind, value) {
        (Kind::Float { min, max }, Value::Float(number)) => (min..=max).contains(number),
        (Kind::Integer { min, max }, Value::Integer(number)) => (min..=max).contains(number),
        (Kind::Choice(choices) | Kind::List { choices, .. }, Value::String(text)) => choices.contains(&text.as_str()),
        (Kind::Text, Value::String(_)) => true,
        _ => false,
    }
}

/// layout 的每一項：(鍵, 控制項, 選項的值)
fn layout_items() -> Vec<(String, String, Vec<Value>)> {
    let layout: Table = LAYOUT.parse().unwrap();
    assert_eq!(layout["version"], Value::Integer(1));
    let sections = layout["section"].as_array().unwrap();
    let items = sections.iter().flat_map(|section| section["item"].as_array().unwrap());
    items
        .map(|item| {
            assert!(item["label"].as_str().is_some_and(|label| !label.is_empty()), "{item}");
            let options = item.get("options").and_then(Value::as_array).map_or_else(Vec::new, |options| {
                options
                    .iter()
                    .map(|option| {
                        assert!(option["label"].as_str().is_some(), "{option}");
                        option["value"].clone()
                    })
                    .collect()
            });
            (item["key"].as_str().unwrap().to_owned(), item["control"].as_str().unwrap().to_owned(), options)
        })
        .collect()
}

/// layout 對到 `key` 的選項值
#[must_use]
pub fn layout_options(key: &str) -> Vec<Value> {
    layout_items().into_iter().find(|(name, _, _)| name == key).map_or_else(Vec::new, |(_, _, options)| options)
}

#[test]
fn the_shipped_schema_matches_the_settings() {
    assert_eq!(SCHEMA, schema_file(), "packaging/kobo/settings-schema.toml 要照 schema_file() 更新");
    let defaults = Table::try_from(Settings::default()).unwrap();
    let named: BTreeSet<String> = KEYS.iter().map(|(name, _)| (*name).to_owned()).collect();
    assert_eq!(leaves(&defaults), named, "Settings 的每個欄位都要在 KEYS");
    for (name, kind) in KEYS {
        let default = lookup(&defaults, name).unwrap();
        let fine = match (kind, default) {
            (Kind::Bool, Value::Boolean(_)) => true,
            (Kind::List { max_items, .. }, Value::Array(items)) => {
                items.len() <= max_items && items.iter().all(|item| fits(kind, item))
            }
            _ => fits(kind, default),
        };
        assert!(fine, "{name} 的預設 {default} 不合型別或範圍");
    }
}

#[test]
fn the_layout_covers_every_key_with_valid_controls() {
    let items = layout_items();
    let mut seen = BTreeSet::new();
    for (key, control, options) in &items {
        assert!(seen.insert(key.clone()), "layout 的 {key} 重複了");
        let (_, kind) = KEYS.iter().find(|(name, _)| name == key).unwrap_or_else(|| panic!("schema 沒有 {key}"));
        let fine = match (control.as_str(), kind) {
            ("switch", Kind::Bool)
            | ("stepper", Kind::Integer { .. } | Kind::Float { .. })
            | ("field" | "text", Kind::Text) => true,
            ("select", Kind::Float { .. } | Kind::Integer { .. } | Kind::Choice(_)) => {
                !options.is_empty() && options.iter().all(|value| fits(*kind, value))
            }
            ("order", Kind::List { choices, .. }) => {
                let values: Vec<&str> = options.iter().filter_map(Value::as_str).collect();
                values == *choices
            }
            _ => false,
        };
        assert!(fine, "layout 的 {key}：{control} 不合型別，或選項不合範圍");
    }
    assert_eq!(seen.len(), KEYS.len(), "每個鍵都要在 layout");
}

#[test]
fn layout_choices_match_the_display_overlay() {
    let floats = |key: &str| layout_options(key).iter().filter_map(Value::as_float).collect::<Vec<_>>();
    let integers = |key: &str| layout_options(key).iter().filter_map(Value::as_integer).collect::<Vec<_>>();
    let widen = |values: &[f32]| values.iter().copied().map(f64::from).map(float).collect::<Vec<_>>();
    let shown = |values: Vec<f64>| values.into_iter().map(float).collect::<Vec<_>>();
    assert_eq!(shown(floats("font-size")), widen(&FONT_SIZES));
    assert_eq!(shown(floats("line-height")), widen(&LINE_HEIGHTS));
    assert_eq!(shown(floats("paragraph-spacing")), widen(&PARAGRAPH_SPACINGS));
    assert_eq!(shown(floats("pen-width")), widen(&PEN_WIDTHS));
    assert_eq!(integers("margin"), MARGINS.map(i64::from));
    assert_eq!(integers("full-refresh-every"), REFRESH_EVERY.map(i64::from));
}
