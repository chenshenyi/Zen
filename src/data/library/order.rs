//! 書庫的排序與篩選：依最近閱讀、加入時間、檔名或任一個自訂欄位排序；只留符合篩選的書（`Filter`）。
//! 數字欄位照大小、文字欄位照字碼；多個值的欄位用第一個值；沒有值的書不論正反都排最後。

use std::cmp::Ordering;
use std::collections::BTreeMap;

use super::{Book, FieldType, Library, Value};
use crate::data::settings::{Filter, Sort, SortBy, UNSET};

/// 比較兩個值：數字照大小，文字照字碼，數字排在文字前面
fn compare(first: &Value, second: &Value) -> Ordering {
    match (first, second) {
        (Value::Number(first), Value::Number(second)) => first.total_cmp(second),
        (Value::Text(first), Value::Text(second)) => first.cmp(second),
        (Value::Number(_), Value::Text(_)) => Ordering::Less,
        (Value::Text(_), Value::Number(_)) => Ordering::Greater,
    }
}

/// 篩選後依 `sort` 排好的書
#[must_use]
pub fn arranged<'a>(library: &'a Library, sort: &Sort, filter: &Filter) -> Vec<&'a Book> {
    let mut books: Vec<&Book> = library.books.iter().filter(|book| matches(library, book, filter)).collect();
    let opened = |book: &Book| library.progress.get(&book.id).map_or(0, |progress| progress.opened);
    let direction = |ordering: Ordering| if sort.descending { ordering.reverse() } else { ordering };
    books.sort_by(|first, second| match sort.by {
        SortBy::Recent => direction(opened(second).cmp(&opened(first)).then_with(|| second.added.cmp(&first.added))),
        SortBy::Added => direction(second.added.cmp(&first.added)),
        SortBy::File => direction(first.path.cmp(&second.path)),
        SortBy::Field => match (first.values(&sort.field).first(), second.values(&sort.field).first()) {
            (Some(first_value), Some(second_value)) => direction(compare(first_value, second_value))
                .then_with(|| library.title(first).cmp(&library.title(second))),
            (Some(_), None) => Ordering::Less,
            (None, Some(_)) => Ordering::Greater,
            (None, None) => library.title(first).cmp(&library.title(second)),
        },
    });
    books
}

/// 某個欄位出現過的值與各有幾本，依值排序（篩選的選項）；有書沒有值時最前面是 `UNSET` 與本數
#[must_use]
pub fn values_of(library: &Library, field: &str) -> Vec<(String, usize)> {
    let number = library.fields.iter().any(|known| known.name == field && known.kind == FieldType::Number);
    let mut counts: BTreeMap<String, (Value, usize)> = BTreeMap::new();
    for value in library.books.iter().flat_map(|book| book.values(field)) {
        counts.entry(value.to_string()).or_insert_with(|| (value.clone(), 0)).1 += 1;
    }
    let mut values: Vec<(Value, String, usize)> =
        counts.into_iter().map(|(text, (value, count))| (value, text, count)).collect();
    if number {
        values.sort_by(|first, second| compare(&first.0, &second.0));
    }
    let missing = library.books.iter().filter(|book| book.values(field).is_empty()).count();
    let unset = (missing > 0).then(|| (UNSET.to_owned(), missing));
    unset.into_iter().chain(values.into_iter().map(|(_, text, count)| (text, count))).collect()
}

/// 這本書符不符合篩選（沒有篩選時都符合）
/// 不能篩選的欄位（書目改過之後設定裡可能還留著）不算
fn matches(library: &Library, book: &Book, filter: &Filter) -> bool {
    filter.matches(|field| {
        let filterable = library.fields.iter().find(|known| known.name == field).is_none_or(|known| known.filter);
        if filterable {
            book.values(field).iter().map(ToString::to_string).collect()
        } else {
            filter.chosen(field).to_vec()
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::library::{Field, Kind, Progress, Show};

    fn book(id: &str, added: u64, values: &[(&str, Value)]) -> Book {
        let mut map: BTreeMap<String, Vec<Value>> = BTreeMap::new();
        for (field, value) in values {
            map.entry((*field).to_owned()).or_default().push(value.clone());
        }
        Book { id: id.to_owned(), path: format!("{id}.epub"), kind: Kind::Epub, added, values: map }
    }

    fn library() -> Library {
        let text = |text: &str| Value::Text(text.to_owned());
        let field = |name: &str, kind| Field { name: name.to_owned(), kind, show: Show::None, filter: true };
        let mut library = Library {
            fields: vec![field("書櫃", FieldType::Tag), field("集數", FieldType::Number)],
            books: vec![
                book("a", 1, &[("書櫃", text("小說")), ("集數", Value::Number(10.0))]),
                book("b", 3, &[("書櫃", text("小說")), ("書櫃", text("長篇")), ("集數", Value::Number(2.0))]),
                book("c", 2, &[("書櫃", text("講義"))]),
            ],
            ..Library::default()
        };
        library.progress.insert("c".to_owned(), Progress { opened: 10, ..Progress::default() });
        library
    }

    fn order(library: &Library, sort: &Sort, filter: &Filter) -> Vec<String> {
        arranged(library, sort, filter).iter().map(|book| book.id.clone()).collect()
    }

    #[test]
    fn sorts_by_recency_date_file_and_fields() {
        let library = library();
        let none = Filter::default();
        assert_eq!(order(&library, &Sort::default(), &none), ["c", "b", "a"], "打開過的在前，再來是新加入的");
        assert_eq!(order(&library, &Sort { by: SortBy::Added, ..Sort::default() }, &none), ["b", "c", "a"]);
        assert_eq!(order(&library, &Sort::field("集數"), &none), ["b", "a", "c"], "數字照大小（2 < 10），沒有值的最後");
        let reverse = Sort { descending: true, ..Sort::field("集數") };
        assert_eq!(order(&library, &reverse, &none), ["a", "b", "c"], "反過來時沒有值的仍在最後");
        assert_eq!(order(&library, &Sort::field("書櫃"), &none), ["a", "b", "c"]);
    }

    #[test]
    fn filters_on_any_of_the_values_and_lists_choices() {
        let library = library();
        let shelf = |value: &str| Filter::one("書櫃", value);
        assert_eq!(order(&library, &Sort::default(), &shelf("小說")), ["b", "a"]);
        assert_eq!(order(&library, &Sort::default(), &shelf("長篇")), ["b"]);
        let numbers = Filter::one("集數", "2");
        assert_eq!(order(&library, &Sort::default(), &numbers), ["b"]);
        let mut either = shelf("講義");
        either.toggle("書櫃", "長篇");
        assert_eq!(order(&library, &Sort::default(), &either), ["c", "b"], "同一個欄位：講義或長篇");
        either.toggle("集數", "2");
        assert_eq!(order(&library, &Sort::default(), &either), ["b"], "不同欄位：還要集數是 2");
        let choices = |field| values_of(&library, field);
        assert_eq!(choices("書櫃"), [("小說".to_owned(), 2), ("講義".to_owned(), 1), ("長篇".to_owned(), 1)]);
        assert_eq!(
            choices("集數"),
            [(UNSET.to_owned(), 1), ("2".to_owned(), 1), ("10".to_owned(), 1)],
            "沒有值的在最前面，數字照大小"
        );
        let mut unset = Filter::one("集數", UNSET);
        assert_eq!(order(&library, &Sort::default(), &unset), ["c"], "沒有集數的書");
        unset.toggle("集數", "10");
        assert_eq!(order(&library, &Sort::default(), &unset), ["c", "a"], "沒有集數或集數是 10");
        unset.toggle("書櫃", "小說");
        assert_eq!(order(&library, &Sort::default(), &unset), ["a"], "還要在小說書櫃");
        let mut closed = library;
        closed.fields.iter_mut().filter(|field| field.name == "集數").for_each(|field| field.filter = false);
        assert_eq!(order(&closed, &Sort::default(), &numbers), ["c", "b", "a"], "不能篩選的欄位留著的條件不算");
    }
}
