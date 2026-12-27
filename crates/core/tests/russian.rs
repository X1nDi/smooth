use smooth_core::date::Date;
use smooth_core::i18n::*;

#[test]
fn russian_interface() {
    set_language("ru");
    assert_eq!(tr("Night light"), "Ночной свет");
    assert_eq!(smooth_core::calc::eval("25% от 200", true), Some(50.0));
    assert!(smooth_core::search::score("учетная", "Учётная запись").is_some());
    assert_eq!(smooth_core::config::Config::parse("[general]\nlanguage = \"ru\"").general.language, "ru");
    assert_eq!(month(3), "Март");
    assert_eq!(long_date(Date::new(2026, 12, 24)), "четверг, 24 декабря");
    assert_eq!(weekday_short(6), "вс");
    assert_eq!(span(5400), "1 ч 30 мин");
    assert_eq!(exact(90), "1 мин 30 с");
    let windows = |n| plural(n, "window", "windows");
    assert_eq!([0, 1, 2, 5, 11, 14, 21, 22, 111].map(windows), ["0 окон", "1 окно", "2 окна", "5 окон", "11 окон", "14 окон", "21 окно", "22 окна", "111 окон"]);
    use smooth_core::quickadd::{duration, parse};
    let t = Date::new(2026, 12, 24);
    let p = |s: &str| parse(s, t, t).map(|e| (e.title, e.day, e.minutes));
    assert_eq!(p("Встреча в пятницу в 15:30"), Some(("Встреча".into(), t.add(1), Some(930))));
    assert_eq!(p("Звонок послезавтра"), Some(("Звонок".into(), t.add(2), None)));
    assert_eq!(duration("1 ч 30 мин"), Some(5400));
    assert_eq!(duration("2,5 минуты"), Some(150));
    set_language("en");
    assert_eq!(tr("Night light"), "Night light");
}

#[test]
fn complete_catalogue() {
    let mut keys = std::collections::HashSet::new();
    for line in include_str!("../src/lang/ru.txt").lines().filter(|l| !l.starts_with('@') && !l.contains('|')) {
        let (key, value) = line.split_once(" = ").unwrap();
        assert!(keys.insert(key) && !value.trim().is_empty() && known(key), "{key}");
        assert_eq!(key.matches("{}").count(), value.matches("{}").count(), "{key}");
    }
    assert_eq!(keys.len(), include_str!("../src/lang/pl.txt").lines().filter(|l| !l.starts_with('@') && !l.contains('|')).count());
}
