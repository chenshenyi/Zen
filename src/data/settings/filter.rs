//! 書庫的篩選：每個欄位勾選幾個值。同一個欄位裡符合任一個就算（OR），不同欄位都要符合（AND）。
//! 設定檔裡是 `[filter]` 表格，`欄位 = ["值", …]`；空字串（`UNSET`）是「這個欄位沒有值的書」。
//! 舊版的 `field`／`value` 兩個字串也讀得懂。

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// 「沒有值」這個選項在設定檔裡的寫法
pub const UNSET: &str = "";
/// 「沒有值」這個選項給人看的文字
pub const UNSET_LABEL: &str = "（未設定）";

/// 給人看的值：空字串是「（未設定）」
#[must_use]
pub fn shown(value: &str) -> &str {
    if value == UNSET { UNSET_LABEL } else { value }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(from = "FilterInput", into = "BTreeMap<String, Vec<String>>")]
pub struct Filter {
    /// 欄位名稱 → 勾選的值（照 Zen 顯示的寫法，數字也是文字）；沒有勾選的欄位不放
    chosen: BTreeMap<String, Vec<String>>,
}

impl Filter {
    /// 只勾一個欄位的一個值
    #[must_use]
    pub fn one(field: &str, value: &str) -> Self {
        let mut filter = Self::default();
        filter.toggle(field, value);
        filter
    }

    #[must_use]
    pub fn is_active(&self) -> bool {
        !self.chosen.is_empty()
    }

    /// 某個欄位勾了哪些值
    #[must_use]
    pub fn chosen(&self, field: &str) -> &[String] {
        self.chosen.get(field).map_or(&[], Vec::as_slice)
    }

    #[must_use]
    pub fn has(&self, field: &str, value: &str) -> bool {
        self.chosen(field).iter().any(|chosen| chosen == value)
    }

    /// 勾選或取消一個值
    pub fn toggle(&mut self, field: &str, value: &str) {
        let values = self.chosen.entry(field.to_owned()).or_default();
        if let Some(position) = values.iter().position(|chosen| chosen == value) {
            values.remove(position);
        } else {
            values.push(value.to_owned());
        }
        if values.is_empty() {
            self.chosen.remove(field);
        }
    }

    /// 不篩這個欄位
    pub fn clear_field(&mut self, field: &str) {
        self.chosen.remove(field);
    }

    /// 每個有勾選的欄位都要有一個值是勾選的（勾了 `UNSET` 時，沒有值也算）；
    /// `values` 給一個欄位、回傳書在這個欄位的值（顯示的寫法）
    pub fn matches(&self, mut values: impl FnMut(&str) -> Vec<String>) -> bool {
        self.chosen.iter().all(|(field, chosen)| {
            let values = values(field);
            if values.is_empty() {
                chosen.iter().any(|value| value == UNSET)
            } else {
                values.iter().any(|value| chosen.contains(value))
            }
        })
    }

    /// 某個欄位勾的值，給人看的寫法以「、」接起來
    #[must_use]
    pub fn shown_values(&self, field: &str) -> String {
        self.chosen(field).iter().map(|value| shown(value)).collect::<Vec<_>>().join("、")
    }

    /// 給人看的條件：「書櫃：小說、長篇　作者：某某」
    #[must_use]
    pub fn label(&self) -> String {
        let parts: Vec<String> =
            self.chosen.keys().map(|field| format!("{field}：{}", self.shown_values(field))).collect();
        parts.join("　")
    }
}

impl From<Filter> for BTreeMap<String, Vec<String>> {
    fn from(filter: Filter) -> Self {
        filter.chosen
    }
}

/// 舊版是 `field = "書櫃"`、`value = "小說"`（`field` 空白不篩選）；新版是欄位對應值的陣列
#[derive(Deserialize)]
#[serde(untagged)]
enum FilterInput {
    Old(OldFilter),
    Chosen(BTreeMap<String, Vec<String>>),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OldFilter {
    #[serde(default)]
    field: String,
    #[serde(default)]
    value: String,
}

impl From<FilterInput> for Filter {
    fn from(input: FilterInput) -> Self {
        match input {
            FilterInput::Old(old) if old.field.is_empty() => Self::default(),
            FilterInput::Old(old) => Self::one(&old.field, &old.value),
            FilterInput::Chosen(chosen) => {
                let mut filter = Self::default();
                for (field, values) in chosen {
                    for value in values {
                        if !filter.has(&field, &value) {
                            filter.toggle(&field, &value);
                        }
                    }
                }
                filter
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn book(field: &str) -> Vec<String> {
        match field {
            "書櫃" => vec!["小說".to_owned(), "長篇".to_owned()],
            "作者" => vec!["甲".to_owned()],
            _ => Vec::new(),
        }
    }

    #[test]
    fn same_field_is_or_and_different_fields_are_and() {
        let mut filter = Filter::default();
        assert!(filter.matches(book), "沒有篩選時都符合");
        filter.toggle("書櫃", "講義");
        assert!(!filter.matches(book));
        filter.toggle("書櫃", "長篇");
        assert!(filter.matches(book), "同一個欄位符合任一個");
        filter.toggle("作者", "乙");
        assert!(!filter.matches(book), "不同欄位都要符合");
        filter.toggle("作者", "甲");
        assert!(filter.matches(book));
        assert_eq!(filter.label(), "作者：乙、甲　書櫃：講義、長篇");
        filter.toggle("作者", "乙");
        filter.toggle("作者", "甲");
        assert!(filter.chosen("作者").is_empty(), "取消到沒有就不篩這個欄位");
        filter.clear_field("書櫃");
        assert!(!filter.is_active());
    }

    #[test]
    fn unset_matches_books_without_values_with_or_inside_and_across_fields() {
        let mut filter = Filter::one("系列", UNSET);
        assert!(filter.matches(book), "沒有系列的書");
        filter.toggle("書櫃", UNSET);
        assert!(!filter.matches(book), "有書櫃的書不算沒有書櫃");
        filter.toggle("書櫃", "長篇");
        assert!(filter.matches(book), "同一個欄位：沒有值或長篇");
        filter.toggle("作者", "乙");
        assert!(!filter.matches(book), "不同欄位都要符合");
        filter.toggle("作者", UNSET);
        assert!(!filter.matches(book), "有作者「甲」，不算沒有作者");
        filter.toggle("作者", "甲");
        assert!(filter.matches(book));
        assert_eq!(filter.label(), "作者：乙、（未設定）、甲　書櫃：（未設定）、長篇　系列：（未設定）");
    }

    #[test]
    fn reads_old_and_new_formats() {
        let read = |text: &str| toml::from_str::<BTreeMap<String, Filter>>(text).unwrap().remove("filter").unwrap();
        assert_eq!(read("[filter]\nfield = \"書櫃\"\nvalue = \"小說\"\n"), Filter::one("書櫃", "小說"));
        assert_eq!(read("[filter]\nfield = \"\"\nvalue = \"\"\n"), Filter::default());
        assert_eq!(read("[filter]\n"), Filter::default());
        let mut both = Filter::one("書櫃", "小說");
        both.toggle("field", "x");
        assert_eq!(
            read("[filter]\n\"書櫃\" = [\"小說\"]\nfield = [\"x\"]\n"),
            both,
            "叫 field 的自訂欄位不會被當成舊版"
        );
        let text = toml::to_string(&BTreeMap::from([("filter", both.clone())])).unwrap();
        assert_eq!(read(&text), both);
        let unset = read("[filter]\n\"系列\" = [\"\", \"長篇\"]\n");
        assert_eq!(unset.chosen("系列"), ["", "長篇"], "空字串是未設定");
        let saved = toml::to_string(&BTreeMap::from([("filter", unset.clone())])).unwrap();
        assert!(saved.contains(r#"["", "#), "存回時留著空字串：{saved}");
        assert_eq!(read(&saved), unset);
    }
}
