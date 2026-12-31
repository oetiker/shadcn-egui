//! Frame cost of the gallery screen in each exported style: the median time
//! and the heap allocations per frame, in a headless `egui::Context` on one
//! thread. A manual tool, not a test:
//! `cargo run --release --example bench_frame --jobs 4 [-- <frames>]`.
//! `-- table [<frames>]` measures a table of 100 and of 1'000'000 rows
//! instead, still and while it scrolls, with the passes per frame.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use shadcn_egui::components::progress::Progress;
use shadcn_egui::components::table::{Column, Table};
use shadcn_egui::reference::{gallery_ui, GalleryState};
use shadcn_egui::{Preset, StyleName, Theme};

/// Counts every allocation and reallocation; frees are not counted.
struct Counting;

static ALLOCS: AtomicU64 = AtomicU64::new(0);

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOCS.fetch_add(1, Ordering::Relaxed);
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        ALLOCS.fetch_add(1, Ordering::Relaxed);
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static GLOBAL: Counting = Counting;

const STYLES: [(&str, StyleName); 7] = [
    ("vega", StyleName::Vega),
    ("nova", StyleName::Nova),
    ("maia", StyleName::Maia),
    ("lyra", StyleName::Lyra),
    ("mira", StyleName::Mira),
    ("luma", StyleName::Luma),
    ("rhea", StyleName::Rhea),
];

/// Frames run before measuring: fonts reach the atlas, layouts settle.
const WARMUP: usize = 20;

// No time and no events: every frame measured is the same static frame.
fn input() -> egui::RawInput {
    egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1280.0, 1420.0),
        )),
        ..Default::default()
    }
}

/// Points per frame of a table's scroll, up and down in turns: slower and
/// faster than a row per frame.
const STEPS: [f32; 3] = [0.0, 10.0, 90.0];
/// The frames of a scroll in one direction: 100 rows have room for them.
const TURN: usize = 20;

/// Frame `i` of a table that scrolls by `step` points per frame.
fn table_input(i: usize, step: f32) -> egui::RawInput {
    let mut raw = input();
    raw.time = Some(i as f64 / 60.0);
    let delta = if (i / TURN).is_multiple_of(2) {
        -step
    } else {
        step
    };
    if step != 0.0 {
        raw.events = vec![
            egui::Event::PointerMoved(egui::pos2(600.0, 700.0)),
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, delta),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Wheel,
                modifiers: egui::Modifiers::NONE,
            },
        ];
    }
    raw
}

fn table_ui(ui: &mut egui::Ui, count: usize, progress: bool) {
    Table::new()
        .columns([Column::exact(200.0), Column::auto(), Column::remainder()])
        .show(ui, |t| {
            t.header(|r| [r.head("Invoice"), r.head("Status"), r.head("Method")]);
            t.rows(count, |row, i| {
                row.show(|r| {
                    r.text(format!("INV{i}"));
                    if progress {
                        r.cell(|ui| ui.add(Progress::new((i % 100) as f32)));
                    } else {
                        r.text("Paid");
                    }
                    r.text("Credit card");
                })
            });
        });
}

fn bench_table(frames: usize) {
    println!("| cells | points/frame | rows | median µs | passes/frame |  ({frames} frames)");
    for progress in [false, true] {
        for step in STEPS {
            for count in [100, 1_000_000] {
                let ctx = egui::Context::default();
                Theme::vega().apply(&ctx);
                let mut times: Vec<Duration> = Vec::with_capacity(frames);
                let mut passes = 0;
                for i in 0..WARMUP + frames {
                    // Still frames first: the fonts and the widths settle.
                    let raw = table_input(i, if i < WARMUP { 0.0 } else { step });
                    let start = Instant::now();
                    let out = ctx.run_ui(raw, |ui| table_ui(ui, count, progress));
                    let time = start.elapsed();
                    if i >= WARMUP {
                        times.push(time);
                        passes += out.platform_output.num_completed_passes;
                    }
                    out.drop_without_applying_deltas();
                }
                times.sort();
                println!(
                    "| {} | {step} | {count} | {:.1} | {:.3} |",
                    if progress { "progress" } else { "text" },
                    times[times.len() / 2].as_secs_f64() * 1e6,
                    passes as f64 / frames as f64
                );
            }
        }
    }
}

fn main() {
    let mut args = std::env::args().skip(1).peekable();
    if args.next_if(|a| a == "table").is_some() {
        bench_table(args.next().and_then(|a| a.parse().ok()).unwrap_or(2000));
        return;
    }
    let frames: usize = args.next().and_then(|a| a.parse().ok()).unwrap_or(3000);
    println!("| style | median µs | allocs/frame |  ({frames} frames)");
    for (name, style) in STYLES {
        let ctx = egui::Context::default();
        let mut state = GalleryState::new(Preset::default().style(style), egui::Theme::Light);
        for _ in 0..WARMUP {
            ctx.run_ui(input(), |ui| gallery_ui(ui, &mut state))
                .drop_without_applying_deltas();
        }
        let mut times: Vec<Duration> = Vec::with_capacity(frames);
        let before = ALLOCS.load(Ordering::Relaxed);
        for _ in 0..frames {
            let raw = input();
            let start = Instant::now();
            ctx.run_ui(raw, |ui| gallery_ui(ui, &mut state))
                .drop_without_applying_deltas();
            times.push(start.elapsed());
        }
        let allocs = ALLOCS.load(Ordering::Relaxed) - before;
        times.sort();
        let median = times[times.len() / 2];
        println!(
            "| {name} | {:.1} | {:.0} |",
            median.as_secs_f64() * 1e6,
            allocs as f64 / frames as f64
        );
    }
}
