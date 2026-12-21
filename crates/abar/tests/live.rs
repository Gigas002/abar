//! abar's Wayland event loop, run in a headless sway: what it draws, and
//! what pointer input does. See `common` for the harness.

mod common;

use common::{
    Abar, BAR_BG, BTN_LEFT, BTN_MIDDLE, BTN_RIGHT, HOVER_BG, ISLAND_BG, Image, Sway, wait_for,
};

/// A custom module whose icon does not exist, so it shows its name.
fn probe_config(extra: &str) -> String {
    format!(
        r#"
[base]
font_name = "sans-serif"
font_size = 16
[modules]
custom = [
    {{ name = "probe", icon = "abar-test-no-such-icon",
       tooltip = "Probe tooltip\nsecond line",
       on_left_click = "echo left >> {{dir}}/clicks",
       on_right_click = "echo right >> {{dir}}/clicks",
       on_middle_click = "echo middle >> {{dir}}/clicks",
       on_scroll_up = "echo up >> {{dir}}/clicks",
       on_scroll_down = "echo down >> {{dir}}/clicks" }},
    {{ name = "menu", icon = "abar-test-no-such-icon", submenu = [
        {{ content = "first", action = "echo first >> {{dir}}/menu" }},
        {{ content = "second", action = "echo second >> {{dir}}/menu" }},
    ] }},
]
{extra}
"#
    )
}

const LAYOUT: &str = r#"
[layout]
left = ["probe"]
right = ["menu"]
"#;

fn top(sway: &Sway) -> Image {
    sway.screenshot(0, 0, common::WIDTH, 80)
}

/// The rows that show some island: the bar's height, as islands fill it.
fn island_rows(img: &Image) -> Vec<u32> {
    (0..img.height)
        .filter(|&y| (0..img.width).any(|x| img.pixel(x, y) == ISLAND_BG))
        .collect()
}

/// `(start, end)` columns of each run of island-colored pixels in row `y`.
fn runs(img: &Image, y: u32, color: [u8; 3]) -> Vec<(u32, u32)> {
    let mut runs = Vec::new();
    let mut start = None;
    for x in 0..=img.width {
        let inside = x < img.width && img.pixel(x, y) == color;
        match (inside, start) {
            (true, None) => start = Some(x),
            (false, Some(s)) => {
                runs.push((s, x));
                start = None;
            }
            _ => {}
        }
    }
    runs
}

/// The bar's islands, left to right, and the y of their middle row.
///
/// Islands are found on their second row, above any text.
fn bar_islands(sway: &Sway) -> (Vec<(u32, u32)>, u32) {
    wait_for("islands drawn", || {
        let img = top(sway);
        let rows = island_rows(&img);
        let found = runs(&img, *rows.get(1)?, ISLAND_BG);
        (found.len() >= 2).then_some((found, rows[rows.len() / 2]))
    })
}

#[test]
fn the_bar_reserves_its_height_and_draws_its_islands() {
    let sway = sway_or_skip!();
    let _abar = Abar::start(&sway, &(probe_config("") + LAYOUT));
    let (islands, _) = bar_islands(&sway);
    let img = top(&sway);
    let rows = island_rows(&img);
    assert!(rows[0] < 10, "the bar is at the top: {rows:?}");
    assert!((20..60).contains(&rows.len()), "bar height {}", rows.len());
    assert!(islands[0].0 < 50, "probe is on the left: {islands:?}");
    assert!(
        islands[1].1 > common::WIDTH - 50,
        "menu on the right: {islands:?}"
    );
    // The bar background between islands is the theme's bar color, and
    // something (the label) is drawn inside the island.
    assert_eq!(img.pixel(common::WIDTH / 2, rows[rows.len() / 2]), BAR_BG);
    let (a, b) = islands[0];
    let mid = rows[rows.len() / 2];
    assert!(
        (a..b).any(|x| ![ISLAND_BG, BAR_BG].contains(&img.pixel(x, mid))),
        "the probe's label is drawn"
    );
}

#[test]
fn buttons_and_the_wheel_run_the_segment_commands() {
    let sway = sway_or_skip!();
    let mut abar = Abar::start(&sway, &(probe_config("") + LAYOUT));
    let (islands, y) = bar_islands(&sway);
    let mut pointer = abar.pointer(&sway);
    pointer.move_to((islands[0].0 + islands[0].1) / 2, y);
    pointer.click(BTN_LEFT);
    abar.wait_for_file("clicks", "left");
    pointer.click(BTN_RIGHT);
    abar.wait_for_file("clicks", "right");
    pointer.click(BTN_MIDDLE);
    abar.wait_for_file("clicks", "middle");
    pointer.wheel(-1);
    abar.wait_for_file("clicks", "up");
    pointer.wheel(2);
    let clicks = wait_for("two downs", || {
        let s = abar.wait_for_file("clicks", "down");
        (s.matches("down").count() == 2).then_some(s)
    });
    assert_eq!(clicks, "left\nright\nmiddle\nup\ndown\ndown\n");
}

#[test]
fn hovering_a_segment_highlights_it_until_the_pointer_leaves() {
    let sway = sway_or_skip!();
    let mut abar = Abar::start(&sway, &(probe_config("") + LAYOUT));
    let (islands, y) = bar_islands(&sway);
    let mut pointer = abar.pointer(&sway);
    pointer.move_to((islands[0].0 + islands[0].1) / 2, y);
    let edge = islands[0].0 + 1;
    let row = island_rows(&top(&sway))[1];
    wait_for("hover highlight", || {
        (top(&sway).pixel(edge, row) == HOVER_BG).then_some(())
    });
    let img = top(&sway);
    assert_eq!(
        img.pixel(islands[1].0 + 1, row),
        ISLAND_BG,
        "only one is lit"
    );
    pointer.move_to(common::WIDTH / 2, 400);
    wait_for("highlight cleared", || {
        let img = top(&sway);
        (img.count(HOVER_BG) == 0).then_some(())
    });
}

#[test]
fn a_submenu_opens_under_its_segment_and_runs_the_picked_item() {
    let sway = sway_or_skip!();
    let mut abar = Abar::start(&sway, &(probe_config("") + LAYOUT));
    let (islands, y) = bar_islands(&sway);
    let bar_height = abar.bar_height();
    let mut pointer = abar.pointer(&sway);
    pointer.move_to((islands[1].0 + islands[1].1) / 2, y);
    pointer.click(BTN_LEFT);

    // The popup is drawn below the bar, at the right edge where the
    // segment is; find its rows.
    let below = |sway: &Sway| sway.screenshot(0, bar_height, common::WIDTH, 200);
    let rows = wait_for("submenu drawn", || {
        let img = below(&sway);
        let rows = island_rows(&img);
        (!rows.is_empty()).then_some(rows)
    });
    let img = below(&sway);
    let cols = runs(&img, rows[1], ISLAND_BG);
    assert!(
        cols[0].1 > common::WIDTH - 60,
        "popup at the right: {cols:?}"
    );

    // Two items: click in the lower half.
    let second_y = bar_height + rows[0] + rows.len() as u32 * 3 / 4;
    pointer.move_to((cols[0].0 + cols[0].1) / 2, second_y);
    pointer.click(BTN_LEFT);
    assert_eq!(abar.wait_for_file("menu", "second"), "second\n");
    wait_for("submenu closed", || {
        (below(&sway).count(ISLAND_BG) == 0).then_some(())
    });
}

#[test]
fn clicking_outside_an_open_submenu_closes_it_without_running_anything() {
    let sway = sway_or_skip!();
    let mut abar = Abar::start(&sway, &(probe_config("") + LAYOUT));
    let (islands, y) = bar_islands(&sway);
    let bar_height = abar.bar_height();
    let below = |sway: &Sway| sway.screenshot(0, bar_height, common::WIDTH, 200);
    let mut pointer = abar.pointer(&sway);
    pointer.move_to((islands[1].0 + islands[1].1) / 2, y);
    pointer.click(BTN_LEFT);
    wait_for("submenu drawn", || {
        (below(&sway).count(ISLAND_BG) > 0).then_some(())
    });
    pointer.move_to(200, 500);
    pointer.click(BTN_LEFT);
    wait_for("submenu closed", || {
        (below(&sway).count(ISLAND_BG) == 0).then_some(())
    });
    assert!(!abar.path("menu").exists());
}

#[test]
fn a_tooltip_shows_under_a_resting_pointer_and_goes_when_it_leaves() {
    let sway = sway_or_skip!();
    let mut abar = Abar::start(&sway, &(probe_config("") + LAYOUT));
    let (islands, y) = bar_islands(&sway);
    let bar_height = abar.bar_height();
    let below = |sway: &Sway| sway.screenshot(0, bar_height, common::WIDTH, 120);
    let mut pointer = abar.pointer(&sway);
    let probe_mid = (islands[0].0 + islands[0].1) / 2;
    pointer.move_to(probe_mid, y);
    abar.wait_for_log("tooltip", "tooltip shown lines=2");

    // A box of two text rows, centred under the probe, with text in it.
    let rows = wait_for("tooltip drawn", || {
        let rows = island_rows(&below(&sway));
        (rows.len() > 20).then_some(rows)
    });
    let img = below(&sway);
    let cols = runs(&img, rows[1], ISLAND_BG);
    assert_eq!(cols.len(), 1, "{cols:?}");
    let centre = (cols[0].0 + cols[0].1) / 2;
    assert!(
        centre.abs_diff(probe_mid) < 4 || cols[0].0 == 0,
        "{cols:?} vs {probe_mid}"
    );
    assert!(img.count(common::FOREGROUND) > 0, "text drawn");

    pointer.move_to(common::WIDTH / 2, 400);
    wait_for("tooltip gone", || {
        (below(&sway).count(ISLAND_BG) == 0).then_some(())
    });

    // A click hides it and still runs the command.
    pointer.move_to(probe_mid, y);
    abar.wait_for_log_count("tooltip again", "tooltip shown", 2);
    pointer.click(BTN_LEFT);
    abar.wait_for_file("clicks", "left");
    wait_for("tooltip hidden by the click", || {
        (below(&sway).count(ISLAND_BG) == 0).then_some(())
    });
}

#[test]
fn a_segment_without_a_tooltip_shows_none() {
    let sway = sway_or_skip!();
    let mut abar = Abar::start(&sway, &(probe_config("") + LAYOUT));
    let (islands, y) = bar_islands(&sway);
    let mut pointer = abar.pointer(&sway);
    pointer.move_to((islands[1].0 + islands[1].1) / 2, y);
    std::thread::sleep(std::time::Duration::from_millis(1200));
    assert!(!abar.log().contains("tooltip shown"), "{}", abar.log());
}

/// `(start, end)` rows of each run of `color` in column `x`.
fn column_runs(img: &Image, x: u32, color: [u8; 3]) -> Vec<(u32, u32)> {
    let mut runs = Vec::new();
    let mut start = None;
    for y in 0..=img.height {
        let inside = y < img.height && img.pixel(x, y) == color;
        match (inside, start) {
            (true, None) => start = Some(y),
            (false, Some(s)) => {
                runs.push((s, y));
                start = None;
            }
            _ => {}
        }
    }
    runs
}

#[test]
fn a_left_bar_runs_down_the_edge_and_opens_its_menu_beside_it() {
    let sway = sway_or_skip!();
    let config = probe_config("") + LAYOUT;
    let config = config.replacen("[base]\n", "[base]\nposition = \"left\"\n", 1);
    let mut abar = Abar::start(&sway, &config);
    let strip = |sway: &Sway| sway.screenshot(0, 0, 200, common::HEIGHT);
    // The islands' columns, found on a row inside the top island, and the islands down
    // the middle of those columns.
    let (cols, islands) = wait_for("islands drawn down the left", || {
        let img = strip(&sway);
        let y = (0..img.height).find(|&y| (0..img.width).any(|x| img.pixel(x, y) == ISLAND_BG))?;
        let cols = runs(&img, y + 2, ISLAND_BG);
        let mid = (cols.first()?.0 + cols.first()?.1) / 2;
        let islands = column_runs(&img, mid, ISLAND_BG);
        (islands.len() >= 2).then_some((cols[0], islands))
    });
    assert!(cols.0 < 10, "the bar is at the left edge: {cols:?}");
    assert!(cols.1 < 120, "and narrow: {cols:?}");
    assert!(islands[0].0 < 20, "probe at the top: {islands:?}");
    let menu = *islands.last().unwrap();
    assert!(
        menu.1 > common::HEIGHT - 20,
        "menu at the bottom: {islands:?}"
    );

    // Its menu opens to the right of the bar, level with the segment.
    let bar_width = cols.1 + cols.0;
    let mut pointer = abar.pointer(&sway);
    pointer.move_to((cols.0 + cols.1) / 2, (menu.0 + menu.1) / 2);
    pointer.click(BTN_LEFT);
    let beside = |sway: &Sway| sway.screenshot(bar_width, 0, 300, common::HEIGHT);
    let (rows, item_cols) = wait_for("submenu drawn beside the bar", || {
        let img = beside(&sway);
        let x = (0..img.width).find(|&x| (0..img.height).any(|y| img.pixel(x, y) == ISLAND_BG))?;
        let rows = column_runs(&img, x + 2, ISLAND_BG);
        let first = *rows.first()?;
        Some((first, runs(&img, first.0 + 2, ISLAND_BG)))
    });
    assert!(item_cols[0].0 < 20, "right beside the bar: {item_cols:?}");
    assert!(
        rows.1 > menu.0,
        "level with the segment: {rows:?}, {menu:?}"
    );

    // Two items: click in the lower half.
    let second_y = rows.0 + (rows.1 - rows.0) * 3 / 4;
    pointer.move_to(bar_width + (item_cols[0].0 + item_cols[0].1) / 2, second_y);
    pointer.click(BTN_LEFT);
    assert_eq!(abar.wait_for_file("menu", "second"), "second\n");
}

#[test]
fn a_bottom_bar_sits_at_the_bottom() {
    let sway = sway_or_skip!();
    let config = probe_config("") + LAYOUT;
    let config = config.replacen("[base]\n", "[base]\nposition = \"bottom\"\n", 1);
    let _abar = Abar::start(&sway, &config);
    let bottom = |sway: &Sway| sway.screenshot(0, common::HEIGHT - 80, common::WIDTH, 80);
    let rows = wait_for("islands drawn at the bottom", || {
        let rows = island_rows(&bottom(&sway));
        (!rows.is_empty()).then_some(rows)
    });
    assert!(
        *rows.last().unwrap() > 70,
        "the bar ends at the bottom: {rows:?}"
    );
    assert!(island_rows(&top(&sway)).is_empty(), "nothing at the top");
}

#[test]
fn sigterm_exits_cleanly() {
    let sway = sway_or_skip!();
    let mut abar = Abar::start(&sway, &(probe_config("") + LAYOUT));
    bar_islands(&sway);
    assert!(abar.terminate().success(), "{}", abar.log());
}

#[cfg(feature = "window")]
mod exec {
    use super::*;

    /// A `window` module fed from a FIFO, so the test decides when lines arrive.
    fn window_config() -> String {
        probe_config(
            r#"
[window]
exec = "[ -p {dir}/window.fifo ] || mkfifo {dir}/window.fifo; echo $$ > {dir}/script.pid; exec cat {dir}/window.fifo"
"#,
        ) + r#"
[layout]
left = ["probe"]
center = ["window"]
right = ["menu"]
"#
    }

    fn fifo(abar: &Abar) -> std::fs::File {
        let path = abar.path("window.fifo");
        std::fs::OpenOptions::new().write(true).open(path).unwrap()
    }

    #[test]
    fn script_lines_change_the_label_and_stop_with_abar() {
        use std::io::Write;
        let sway = sway_or_skip!();
        let mut abar = Abar::start(&sway, &window_config());
        abar.wait_for_file("script.pid", "\n");
        let width_of_center = |sway: &Sway| {
            let img = top(sway);
            let rows = island_rows(&img);
            runs(&img, rows[1], ISLAND_BG)
                .into_iter()
                .find(|(a, b)| a < &(common::WIDTH / 2) && b > &(common::WIDTH / 2))
                .map(|(a, b)| b - a)
        };
        let mut f = fifo(&abar);
        writeln!(f, r#"{{"text":"short","tooltip":"from the script"}}"#).unwrap();
        let short = wait_for("short label", || width_of_center(&sway));
        let mut pointer = abar.pointer(&sway);
        let (_, y) = bar_islands(&sway);
        pointer.move_to(common::WIDTH / 2, y);
        abar.wait_for_log("script tooltip", "tooltip shown lines=1");
        pointer.move_to(common::WIDTH / 2, 400);
        writeln!(f, r#"{{"text":"a much much longer window title"}}"#).unwrap();
        wait_for("label grows", || {
            width_of_center(&sway).filter(|w| *w > short + 50)
        });

        let pid: i32 = abar
            .wait_for_file("script.pid", "\n")
            .trim()
            .parse()
            .unwrap();
        assert!(abar.terminate().success());
        wait_for("script stopped", || {
            (!std::path::Path::new(&format!("/proc/{pid}")).exists()).then_some(())
        });
    }
}

#[cfg(feature = "tray")]
mod tray {
    use super::*;

    #[test]
    fn tray_items_appear_and_clicks_carry_their_id() {
        let sway = sway_or_skip!();
        let config = probe_config(
            r#"
[tray]
exec = "echo '[{\"app_id\":\"org.test.One\",\"title\":\"One\",\"status\":\"Active\",\"icon_handle\":null,\"tooltip_title\":\"One\",\"tooltip_description\":\"<b>all</b> good\"},{\"app_id\":\"org.test.Hidden\",\"title\":\"Hidden\",\"status\":\"Passive\",\"icon_handle\":null}]'; exec sleep 600"
feed_id = true
on_left_click = "echo clicked >> {dir}/tray"
"#,
        ) + r#"
[layout]
left = ["probe"]
right = [["tray"], ["menu"]]
"#;
        let mut abar = Abar::start(&sway, &config);
        // probe, tray, menu.
        let (islands, y) = wait_for("tray island", || {
            let (found, y) = bar_islands(&sway);
            (found.len() == 3).then_some((found, y))
        });
        let mut pointer = abar.pointer(&sway);
        pointer.move_to((islands[1].0 + islands[1].1) / 2, y);
        abar.wait_for_log("tray tooltip", "tooltip shown lines=2");
        pointer.click(BTN_LEFT);
        assert_eq!(
            abar.wait_for_file("tray", "org.test"),
            "clicked org.test.One\n"
        );
    }
}

/// On scaled outputs the bar is drawn at the output's scale, not upscaled.
///
/// sway is told to upscale with nearest-neighbour filtering, so a buffer
/// drawn at scale 1 comes out as repeated pixels: at scale 2 every aligned
/// 2×2 block is one color, and at scale 1.5 one column of every three
/// repeats its neighbour. A bar drawn at the output's scale breaks both patterns
/// wherever there is text.
mod hidpi {
    use super::*;

    fn scaled(scale: &str) -> (Sway, Abar) {
        let sway = Sway::start().expect("checked by the caller");
        sway.msg(&[
            "output",
            "HEADLESS-1",
            "scale",
            scale,
            "scale_filter",
            "nearest",
        ]);
        let abar = Abar::start(&sway, &(probe_config("") + LAYOUT));
        bar_islands(&sway);
        (sway, abar)
    }

    /// Pixels of the probe island's text rows, physical.
    fn probe_text(sway: &Sway, abar: &Abar) -> Image {
        let (islands, _) = bar_islands(sway);
        sway.screenshot(
            islands[0].0,
            0,
            islands[0].1 - islands[0].0,
            abar.bar_height(),
        )
    }

    #[test]
    fn scale_2_draws_at_twice_the_resolution() {
        if Sway::start().is_none() {
            return;
        }
        // The height depends on the font, so take it at scale 1 first.
        let sway = Sway::start().expect("checked above");
        let mut abar = Abar::start(&sway, &(probe_config("") + LAYOUT));
        bar_islands(&sway);
        let logical = abar.bar_height();
        sway.msg(&[
            "output",
            "HEADLESS-1",
            "scale",
            "2",
            "scale_filter",
            "nearest",
        ]);
        abar.wait_for_log("repaint at scale 2", "scale=2.0");
        bar_islands(&sway);
        assert_eq!(abar.bar_height(), logical, "the height stays logical");
        let img = probe_text(&sway, &abar);
        assert_eq!(img.height, 2 * logical, "twice as many physical rows");
        let mixed = (0..img.height / 2)
            .flat_map(|by| (0..img.width / 2).map(move |bx| (bx * 2, by * 2)))
            .filter(|&(x, y)| {
                let p = img.pixel(x, y);
                [(1, 0), (0, 1), (1, 1)]
                    .iter()
                    .any(|&(dx, dy)| img.pixel(x + dx, y + dy) != p)
            })
            .count();
        assert!(mixed > 20, "only {mixed} 2×2 blocks have detail: upscaled");
    }

    #[test]
    fn scale_1_5_draws_at_one_and_a_half_times_the_resolution() {
        if Sway::start().is_none() {
            return;
        }
        let (sway, abar) = scaled("1.5");
        let img = probe_text(&sway, &abar);
        // Upscaled, one of the three column phases never differs.
        let differing = (0..3)
            .map(|o| {
                (0..img.height)
                    .flat_map(|y| (0..img.width / 3).map(move |k| (3 * k + o, y)))
                    .filter(|&(x, y)| x + 1 < img.width && img.pixel(x, y) != img.pixel(x + 1, y))
                    .count()
            })
            .min()
            .unwrap();
        assert!(
            differing > 20,
            "only {differing} column pairs differ: upscaled"
        );
    }
}
