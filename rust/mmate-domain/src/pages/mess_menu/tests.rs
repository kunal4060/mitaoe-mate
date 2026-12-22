use super::*;

fn sample_rows() -> Vec<Vec<String>> {
    vec![
        vec![
            "MITAOE MESS MENU FOR THE MONTH OF OCTOBER".into(),
            "".into(),
            "".into(),
            "".into(),
            "".into(),
        ],
        vec![
            "Day".into(),
            "Breakfast".into(),
            "Lunch".into(),
            "Snacks".into(),
            "Dinner".into(),
        ],
        vec![
            "Thu\n1, 15, 29".into(),
            "Idli".into(),
            "Aloo Mutter Curry (1), Chickpea Masala (15, 29)".into(),
            "Samosa (2)".into(),
            "Chicken Curry (Non-Veg)".into(),
        ],
        vec![
            "".into(),
            "Chutney".into(),
            "Rice".into(),
            "".into(),
            "Curd".into(),
        ],
        vec![
            "Fri 2, 16".into(),
            "Dosa".into(),
            "Dal".into(),
            "Tea".into(),
            "Paneer".into(),
        ],
        vec![
            "Instructions".into(),
            "".into(),
            "".into(),
            "".into(),
            "".into(),
        ],
        vec![
            "1. Carry your ID card\n2. No outside food".into(),
            "".into(),
            "".into(),
            "".into(),
            "".into(),
        ],
    ]
}

fn table(name: &str, rows: Vec<Vec<String>>) -> MessTable {
    MessTable {
        name: name.into(),
        rows,
    }
}

fn item(name: &str) -> MessItem {
    MessItem {
        name: name.into(),
        non_veg: false,
    }
}

fn non_veg_item(name: &str) -> MessItem {
    MessItem {
        name: name.into(),
        non_veg: true,
    }
}

fn item_names(sheet: &MessSheet, day: i32, meal: Meal) -> Vec<String> {
    sheet
        .items_for(day, meal)
        .into_iter()
        .map(|i| i.name)
        .collect()
}

fn block_of(sheet: &MessSheet, day: i32) -> Option<Vec<i32>> {
    sheet
        .days
        .iter()
        .find(|d| d.day == day)
        .map(|d| d.block.clone())
}

#[test]
fn parses_month_blocks_and_instructions() {
    let menu = parse_mess_menu(
        vec![
            table("Veg & Non-Veg ", sample_rows()),
            table("Notes", vec![vec!["nothing".into()]]),
        ],
        None,
    )
    .unwrap();
    assert_eq!(menu.sheets.len(), 1);
    let sheet = &menu.sheets[0];
    assert_eq!(sheet.name, "Veg & Non-Veg");
    assert_eq!(menu.month, Some(10));
    assert_eq!(block_of(sheet, 15), Some(vec![1, 15, 29]));
    assert_eq!(
        item_names(sheet, 29, Meal::Breakfast),
        vec!["Idli", "Chutney"]
    );
    assert_eq!(
        sheet.instructions,
        vec!["Carry your ID card", "No outside food"]
    );
    assert_eq!(item_names(sheet, 16, Meal::Breakfast), vec!["Dosa"]);
}

#[test]
fn resolves_date_variants_quantities_and_non_veg() {
    let sheet = parse_mess_menu(vec![table("M", sample_rows())], None)
        .unwrap()
        .sheets
        .into_iter()
        .next()
        .unwrap();
    assert_eq!(
        sheet.items_for(1, Meal::Lunch),
        vec![item("Aloo Mutter Curry"), item("Rice")]
    );
    assert_eq!(
        sheet.items_for(15, Meal::Lunch),
        vec![item("Chickpea Masala"), item("Rice")]
    );
    assert_eq!(sheet.items_for(1, Meal::Snacks), vec![item("Samosa (2)")]);
    assert_eq!(
        sheet.items_for(1, Meal::Dinner)[0],
        non_veg_item("Chicken Curry")
    );
    assert_eq!(
        resolve_mess_item("Kheer (1)".into(), 15, vec![1, 15, 29]),
        None
    );
}

#[test]
fn refuses_other_spreadsheets() {
    let err =
        parse_mess_menu(vec![table("S", vec![vec!["a".into(), "b".into()]])], None).unwrap_err();
    assert_eq!(
        err,
        MessMenuError::Format {
            reason: "This spreadsheet doesn't look like a mess menu.".into()
        }
    );
}

#[test]
fn current_or_next_meal_and_year() {
    let defaults = default_meal_windows();
    assert_eq!(
        current_or_next_meal(0, defaults.clone()),
        Some(Meal::Breakfast)
    );
    assert_eq!(
        current_or_next_meal(9 * 60, defaults.clone()),
        Some(Meal::Lunch)
    );
    assert_eq!(current_or_next_meal(21 * 60, defaults), None);
    assert_eq!(
        mess_menu_year(Some(10), "Menu October 2025", 2026, 11),
        2025
    );
    assert_eq!(mess_menu_year(Some(1), "Menu", 2026, 11), 2027);
    assert_eq!(mess_menu_year(Some(12), "Menu", 2026, 2), 2025);
    assert_eq!(mess_menu_year(None, "Menu", 2026, 2), 2026);
}

#[test]
fn weekday_decides_conflicting_dates_and_fills_the_fortnight() {
    // November 2026 starts on a Sunday: 10 and 24 are Tuesdays, 25 a Wednesday, 26 a Thursday.
    let rows = vec![
        vec![
            "MESS MENU FOR THE MONTH OF NOVEMBER".into(),
            "".into(),
            "".into(),
            "".into(),
            "".into(),
        ],
        vec![
            "Day".into(),
            "Breakfast".into(),
            "Lunch".into(),
            "Snacks".into(),
            "Dinner".into(),
        ],
        vec![
            "Tue\n10, 25".into(),
            "Dosa".into(),
            "".into(),
            "".into(),
            "".into(),
        ],
        vec![
            "Wed / 11, 26".into(),
            "Vada".into(),
            "".into(),
            "".into(),
            "".into(),
        ],
        vec![
            "Thu      12, 26".into(),
            "Poori".into(),
            "".into(),
            "".into(),
            "".into(),
        ],
    ];
    let sheet = parse_mess_menu(vec![table("M", rows.clone())], Some(2026))
        .unwrap()
        .sheets
        .into_iter()
        .next()
        .unwrap();
    assert_eq!(item_names(&sheet, 24, Meal::Breakfast), vec!["Dosa"]);
    assert_eq!(item_names(&sheet, 25, Meal::Breakfast), vec!["Vada"]);
    assert_eq!(item_names(&sheet, 26, Meal::Breakfast), vec!["Poori"]);
    assert_eq!(block_of(&sheet, 24), Some(vec![10, 24]));
    // Without the year, the dates stay as listed and the first block keeps a duplicate.
    let raw = parse_mess_menu(vec![table("M", rows)], None)
        .unwrap()
        .sheets
        .into_iter()
        .next()
        .unwrap();
    assert_eq!(item_names(&raw, 25, Meal::Breakfast), vec!["Dosa"]);
    assert_eq!(item_names(&raw, 26, Meal::Breakfast), vec!["Vada"]);
}

#[test]
fn diet_tags_follow_their_variant_and_day_cells_are_real_weekdays() {
    // The non-veg tag sits with the egg variant only.
    assert_eq!(
        resolve_mess_item(
            "Egg Curry (Non-Veg) (1), Paneer (15)".into(),
            15,
            vec![1, 15, 29]
        ),
        Some(item("Paneer"))
    );
    assert_eq!(
        resolve_mess_item(
            "Egg Curry (1) (Non-Veg), Paneer (15)".into(),
            15,
            vec![1, 15, 29]
        ),
        Some(item("Paneer"))
    );
    assert_eq!(
        resolve_mess_item(
            "Paneer (1), Egg Curry (15) (Non-Veg)".into(),
            1,
            vec![1, 15, 29]
        ),
        Some(item("Paneer"))
    );
    assert_eq!(
        resolve_mess_item(
            "Paneer (1), Egg Curry (15) (Non-Veg)".into(),
            15,
            vec![1, 15, 29]
        ),
        Some(non_veg_item("Egg Curry"))
    );
    // The Special sheet's diet tags count too.
    assert_eq!(
        resolve_mess_item("Egg Curry (Special Non-Veg)".into(), 1, vec![1]),
        Some(non_veg_item("Egg Curry"))
    );
    assert_eq!(
        resolve_mess_item("Paneer Bhurji (Special Veg)".into(), 1, vec![1]),
        Some(item("Paneer Bhurji"))
    );
    // Spaced date lists still resolve as variants.
    assert_eq!(
        resolve_mess_item(
            "Aloo ( 1 ), Chickpea ( 15, 29 )".into(),
            29,
            vec![1, 15, 29]
        ),
        Some(item("Chickpea"))
    );
    // A dish cell or a year is not a day block; an ordinal date list is.
    assert_eq!(parse_day_cell("Sundae 2"), None);
    assert_eq!(parse_day_cell("Satay 1"), None);
    assert_eq!(parse_day_cell("Thu 2026"), None);
    assert_eq!(parse_day_cell("Thu 32"), None);
    assert_eq!(parse_day_cell("Thursday 1st, 15th"), Some((4, vec![1, 15])));
    // The first month named in the title wins, as a whole word.
    assert_eq!(
        menu_month_in_cell("mess menu for october (november menu follows)"),
        Some(10)
    );
    assert_eq!(menu_month_in_cell("octoberfest menu"), None);
    // Three copies of one meal are not a header.
    assert_eq!(
        distinct_meals(&find_meal_columns(&[
            "Breakfast".into(),
            "Breakfast".into(),
            "Breakfast".into()
        ])),
        1
    );
    // A filename year after underscores still counts.
    assert_eq!(
        mess_menu_year(Some(10), "mess_menu_oct_2025.xlsx", 2026, 11),
        2025
    );
    // A dish mentioning instructions does not end the menu, and a heading
    // row's own first instruction is kept.
    let rows = vec![
        vec!["MESS MENU FOR THE MONTH OF OCTOBER".into()],
        vec![
            "Day".into(),
            "Breakfast".into(),
            "Lunch".into(),
            "Snacks".into(),
            "Dinner".into(),
        ],
        vec![
            "Thu 1".into(),
            "Instruction special thali".into(),
            "".into(),
            "".into(),
            "".into(),
        ],
        vec![
            "Fri 2".into(),
            "Dosa".into(),
            "".into(),
            "".into(),
            "".into(),
        ],
        vec!["Instructions: Carry your ID card".into()],
        vec!["1.5 litre bottles only".into()],
    ];
    let sheet = parse_mess_menu(vec![table("M", rows)], None)
        .unwrap()
        .sheets
        .into_iter()
        .next()
        .unwrap();
    assert_eq!(item_names(&sheet, 2, Meal::Breakfast), vec!["Dosa"]);
    assert_eq!(
        sheet.instructions,
        vec!["Carry your ID card", "1.5 litre bottles only"]
    );
}

#[derive(serde::Deserialize)]
struct RawTable {
    name: String,
    rows: Vec<Vec<String>>,
}

#[test]
fn reads_the_november_2026_menu() {
    let tables: Vec<MessTable> = serde_json::from_str::<Vec<RawTable>>(NOV_2026_TABLES)
        .unwrap()
        .into_iter()
        .map(|t| MessTable {
            name: t.name,
            rows: t.rows,
        })
        .collect();
    let menu = parse_mess_menu(tables, Some(2026)).unwrap();
    let names: Vec<&str> = menu.sheets.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, vec!["Veg & Non-Veg", "Special"]);
    assert_eq!(menu.month, Some(11));
    let sheet = &menu.sheets[0];
    // Every date of the month has exactly one block.
    let day_keys: Vec<i32> = sheet.days.iter().map(|d| d.day).collect();
    assert_eq!(day_keys, (1..=30).collect::<Vec<_>>());
    assert_eq!(block_of(sheet, 8), Some(vec![8, 22]));
    let breakfast8 = sheet.items_for(8, Meal::Breakfast);
    assert_eq!(breakfast8.first().unwrap().name, "Shavige Bath");
    assert_eq!(breakfast8.last().unwrap(), &non_veg_item("Egg Bhurji"));
    assert_eq!(
        sheet.items_for(8, Meal::Snacks).first().unwrap().name,
        "Dahi Papdi Chat"
    );
    assert_eq!(
        sheet.items_for(24, Meal::Breakfast).first().unwrap().name,
        "Ghee Podi Dosa (2 Pcs Thin)"
    );
    assert_eq!(
        sheet.items_for(25, Meal::Breakfast).first().unwrap().name,
        "Methu Vada (Big size 3pcs, if not 4pcs)"
    );
    assert_eq!(
        sheet.items_for(26, Meal::Breakfast).first().unwrap().name,
        "Methi Poori (3 Pcs standard size)"
    );
    assert_eq!(
        sheet.items_for(3, Meal::Breakfast).first().unwrap().name,
        "Onion Dosa - 2 Pcs Std Size"
    );
    assert_eq!(
        sheet.items_for(17, Meal::Breakfast).first().unwrap().name,
        "Masala Dosa - 2 Pcs Std Size"
    );
    let paneer = sheet
        .items_for(2, Meal::Dinner)
        .into_iter()
        .find(|i| i.name.contains("Paneer"))
        .unwrap();
    assert_eq!(paneer, item("Paneer Butter Masala"));
    assert!(
        sheet
            .instructions
            .first()
            .unwrap()
            .starts_with("Thick curd must be served")
    );
}

/// The November 2026 menu as Kotlin decodes it, also read by the app crate's mess tests.
const NOV_2026_TABLES: &str = include_str!("nov_2026.json");

#[test]
fn late_anchor_fills_the_earlier_fortnight_and_only_a_menu_sheet_names_the_month() {
    // October 2026 starts on a Thursday (1, 15, 29): a block listing only
    // the 29th fills 15 and then 1, not just the nearer fortnight.
    let rows = vec![
        vec!["MESS MENU FOR THE MONTH OF OCTOBER".into()],
        vec![
            "Day".into(),
            "Breakfast".into(),
            "Lunch".into(),
            "Snacks".into(),
            "Dinner".into(),
        ],
        vec![
            "Thu 29".into(),
            "Dosa".into(),
            "".into(),
            "".into(),
            "".into(),
        ],
    ];
    let sheet = parse_mess_menu(vec![table("M", rows)], Some(2026))
        .unwrap()
        .sheets
        .into_iter()
        .next()
        .unwrap();
    assert_eq!(block_of(&sheet, 1), Some(vec![1, 15, 29]));
    assert_eq!(item_names(&sheet, 1, Meal::Breakfast), vec!["Dosa"]);
    assert_eq!(item_names(&sheet, 15, Meal::Breakfast), vec!["Dosa"]);

    // A cover sheet with a meal header but no day block does not name the
    // month (and so the year) for the real menu behind it.
    let cover = vec![
        vec!["MESS MENU FOR THE MONTH OF NOVEMBER".into()],
        vec![
            "Day".into(),
            "Breakfast".into(),
            "Lunch".into(),
            "Snacks".into(),
            "Dinner".into(),
        ],
        vec!["Notes".into(), "x".into(), "".into(), "".into(), "".into()],
    ];
    assert_eq!(
        detect_mess_menu_month(&[table("Cover", cover), table("M", sample_rows())]),
        Some(10)
    );

    // "and" joins dates as a word; a dish word made of a/n/d letters does not.
    assert_eq!(parse_day_cell("Thu 1 and 15"), Some((4, vec![1, 15])));
    assert_eq!(parse_day_cell("Thu 1 anda 15"), None);

    // A partial custom window set mixes with the defaults: the sooner meal
    // wins even when it is later in meal order.
    let partial = vec![MealWindow {
        start: 18 * 60,
        end: 19 * 60,
    }];
    assert_eq!(
        current_or_next_meal(10 * 60, partial.clone()),
        Some(Meal::Lunch)
    );
    assert_eq!(
        current_or_next_meal(18 * 60 + 30, partial),
        Some(Meal::Breakfast)
    );
}
