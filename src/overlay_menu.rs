//! GDI front end; all window/input state lives on the overlay thread.
use std::cell::{Cell, RefCell};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};
use windows::Win32::System::SystemInformation::GetSystemDirectoryW;
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, s, w};

use crate::menu::{
    self, Anchor, Channel, Chord, MenuLanguage, Nav, Row, Settings, Store, YieldMode,
};

#[derive(Clone, Copy)]
pub(super) enum Input {
    Up,
    Down,
    Left,
    Right,
    Confirm,
    Back,
    Press([i32; 2]),
    Drag([i32; 2]),
    Release([i32; 2]),
    CancelDrag,
}

thread_local! {
    static ACTIVE: Cell<bool> = const { Cell::new(false) };
    static INPUT: RefCell<Vec<Input>> = const { RefCell::new(Vec::new()) };
}

pub(super) fn set_active(active: bool) {
    ACTIVE.set(active);
    if !active {
        INPUT.with_borrow_mut(Vec::clear);
    }
}

pub(super) fn active() -> bool {
    ACTIVE.get()
}

pub(super) fn drain(mut consume: impl FnMut(Input)) {
    INPUT
        .with_borrow_mut(|queue| {
            // Process a batch outside the borrow: capture changes can reenter wndproc.
            std::mem::take(queue)
        })
        .into_iter()
        .for_each(&mut consume);
}

pub(super) fn message(m: u32, wp: WPARAM, lp: LPARAM) -> bool {
    let xy = || [lp.0 as i16 as i32, (lp.0 >> 16) as i16 as i32];
    let input = match m {
        WM_LBUTTONDOWN => Input::Press(xy()),
        WM_LBUTTONUP => Input::Release(xy()),
        WM_MOUSEMOVE if wp.0 & 1 != 0 => Input::Drag(xy()),
        WM_CAPTURECHANGED | WM_CANCELMODE => Input::CancelDrag,
        WM_KEYDOWN => match wp.0 {
            0x26 => Input::Up,
            0x28 | 0x09 => Input::Down,
            0x25 => Input::Left,
            0x27 => Input::Right,
            0x0d => Input::Confirm,
            0x1b => Input::Back,
            _ => return true,
        },
        _ => return false,
    };
    INPUT.with_borrow_mut(|queue| queue.push(input));
    true
}

pub(super) fn label(english: bool, index: usize) -> &'static str {
    let text = if english {
        include_str!("../datos/menu.en.txt")
    } else {
        include_str!("../datos/menu.es.txt")
    };
    text.lines().nth(index).unwrap_or_default()
}

// ---- Panel geometry (logical units, designed at 1080p) --------------------

pub(super) const PANEL_W: i32 = 720;
/// Maximum panel height (both channels unanchored), used to fit the scale.
pub(super) const PANEL_H: i32 = 1020;
pub(super) const PANEL_RADIUS: i32 = 18;
pub(super) const PANEL_SHADOW: i32 = 18;
const MOVING_W: i32 = 440;
const MOVING_H: i32 = 124;

const ROW_X: i32 = 16;
const ROW_W: i32 = 688;
const ROW_H: i32 = 32;
const CONTENT_TOP: i32 = 170;
const SECTION_H: i32 = 20;
const SLIDER_X: i32 = 398;
const SLIDER_W: i32 = 200;
const SEG_X: i32 = 426;
const SEG_W: i32 = 270;
const SEG_RIGHT: i32 = SEG_X + SEG_W;
/// Interior padding on each side of a segment label, plus the gap between
/// the outer capsule and the inner segment.
const SEGMENT_PAD: i32 = 8;
const SEGMENT_INSET: i32 = 2;
/// Minimum gap between a row label and the control area on its right.
const LABEL_GAP: i32 = 14;
const SWITCH_X: i32 = 646;
const SWITCH_W: i32 = 50;
const SWITCH_H: i32 = 24;
/// Text column of the on/off state, to the left of the switch.
const SWITCH_TEXT_X: i32 = 584;
const SWITCH_TEXT_W: i32 = 50;
const PREVIEW_X: i32 = 24;
const PREVIEW_Y: i32 = 94;
const PREVIEW_W: i32 = 672;
const PREVIEW_H: i32 = 64;
const FOOTER_GAP: i32 = 12;
const HELP1_DELTA: i32 = 10;
const HELP2_DELTA: i32 = 29;
const FOOTER_BOTTOM: i32 = 24;

/// Section title label index and visible rows for the current anchor choice.
fn groups(anchor: Anchor) -> Vec<(usize, Vec<Row>)> {
    let mut podcast = vec![Row::Podcasts, Row::YieldPodcast];
    if !anchor.podcast_anchored() {
        podcast.extend([
            Row::PodcastSize,
            Row::PodcastOpacity,
            Row::PodcastOutline,
            Row::PodcastShadow,
            Row::PodcastMove,
            Row::PodcastReset,
        ]);
    }
    let mut police = vec![Row::Police, Row::YieldPolice];
    if !anchor.police_anchored() {
        police.extend([
            Row::PoliceSize,
            Row::PoliceOpacity,
            Row::PoliceOutline,
            Row::PoliceShadow,
            Row::PoliceMove,
            Row::PoliceReset,
        ]);
    }
    vec![
        (33, vec![Row::Anchor, Row::Names, Row::Language, Row::Minimum]),
        (34, podcast),
        (35, police),
        (38, vec![Row::MenuLanguage, Row::Close]),
    ]
}

pub(super) struct PanelGeometry {
    pub groups: Vec<(usize, [i32; 4], Vec<(Row, [i32; 4])>)>,
    pub footer_line_y: i32,
    pub help1_y: i32,
    pub help2_y: i32,
    pub height: i32,
}

/// Dynamic panel layout: rows appear only while their channel is unanchored.
pub(super) fn group_geometry(anchor: Anchor) -> PanelGeometry {
    let mut y = CONTENT_TOP;
    let mut out = Vec::new();
    for (label, rows) in groups(anchor) {
        let header = [ROW_X, y, ROW_W, SECTION_H];
        y += SECTION_H;
        let mut list = Vec::with_capacity(rows.len());
        for row in rows {
            list.push((row, [ROW_X, y, ROW_W, ROW_H]));
            y += ROW_H;
        }
        out.push((label, header, list));
    }
    let footer_line_y = y + FOOTER_GAP;
    let help1_y = footer_line_y + HELP1_DELTA;
    let help2_y = footer_line_y + HELP2_DELTA;
    PanelGeometry {
        groups: out,
        footer_line_y,
        help1_y,
        help2_y,
        height: help2_y + FOOTER_BOTTOM,
    }
}

fn row_label(row: Row) -> usize {
    match row {
        Row::Anchor => 0,
        Row::PodcastSize | Row::PoliceSize => 1,
        Row::PodcastOpacity | Row::PoliceOpacity => 2,
        Row::Names => 3,
        Row::Podcasts => 4,
        Row::YieldPodcast => 5,
        Row::Police => 6,
        Row::YieldPolice => 7,
        Row::Language => 8,
        Row::Minimum => 9,
        Row::PodcastOutline | Row::PoliceOutline => 10,
        Row::PodcastShadow | Row::PoliceShadow => 11,
        Row::PodcastMove | Row::PoliceMove => 12,
        Row::PodcastReset | Row::PoliceReset => 13,
        Row::Close => 14,
        Row::MenuLanguage => 45,
    }
}

/// Footer description line for each row (texts 46..61 plus 66..77 for the
/// per-channel own rows).
fn row_desc(row: Row) -> usize {
    match row {
        Row::Anchor => 46,
        Row::Names => 47,
        Row::Language => 48,
        Row::Minimum => 49,
        Row::Podcasts => 50,
        Row::YieldPodcast => 51,
        Row::Police => 52,
        Row::YieldPolice => 53,
        Row::PodcastSize => 66,
        Row::PodcastOpacity => 67,
        Row::PodcastOutline => 68,
        Row::PodcastShadow => 69,
        Row::PodcastMove => 70,
        Row::PodcastReset => 71,
        Row::PoliceSize => 72,
        Row::PoliceOpacity => 73,
        Row::PoliceOutline => 74,
        Row::PoliceShadow => 75,
        Row::PoliceMove => 76,
        Row::PoliceReset => 77,
        Row::MenuLanguage => 60,
        Row::Close => 61,
    }
}

#[derive(Clone, Copy)]
pub(super) struct Layout {
    pub scale: f32,
    pub left: i32,
    pub top: i32,
}

impl Layout {
    pub fn new([w, h]: [i32; 2], dpi: u32) -> Self {
        let left = (w as f32 * 0.035).round() as i32;
        let top = (h as f32 * 0.015).round() as i32 + 3;
        // Leave a small margin on the right/bottom so the shadow never clips.
        let fit_h = (h - top - 16).max(1) as f32 / PANEL_H as f32;
        let fit_w = (w - left - 16).max(1) as f32 / PANEL_W as f32;
        let scale = (h as f32 / 1080.0)
            .max(dpi.max(96) as f32 / 96.0)
            .min(fit_h)
            .min(fit_w)
            .clamp(0.1, 3.0);
        Self { scale, left, top }
    }
    pub(super) fn px(self, v: i32) -> i32 {
        (v as f32 * self.scale).round() as i32
    }
    pub(super) fn local(self, [x, y]: [i32; 2]) -> [i32; 2] {
        [
            ((x - self.left) as f32 / self.scale).floor() as i32,
            ((y - self.top) as f32 / self.scale).floor() as i32,
        ]
    }
    pub(super) fn rect(self, x: i32, y: i32, w: i32, h: i32) -> RECT {
        RECT {
            left: self.left + self.px(x),
            top: self.top + self.px(y),
            right: self.left + self.px(x + w),
            bottom: self.top + self.px(y + h),
        }
    }
    pub fn corner_radius(self) -> i32 {
        self.px(PANEL_RADIUS)
    }
    pub fn shadow_radius(self) -> i32 {
        self.px(PANEL_SHADOW)
    }
}

pub(super) fn row_slots(layout: Layout, anchor: Anchor) -> Vec<(Row, RECT)> {
    group_geometry(anchor)
        .groups
        .into_iter()
        .flat_map(|(_, _, rows)| {
            rows.into_iter()
                .map(move |(row, [x, y, w, h])| (row, layout.rect(x, y, w, h)))
        })
        .collect()
}

fn row_at(layout: Layout, xy: [i32; 2], anchor: Anchor) -> Option<Row> {
    row_slots(layout, anchor)
        .into_iter()
        .find(|(_, r)| (r.left..r.right).contains(&xy[0]) && (r.top..r.bottom).contains(&xy[1]))
        .map(|(row, _)| row)
}

fn move_row(channel: Channel) -> Row {
    match channel {
        Channel::Podcast => Row::PodcastMove,
        Channel::Police => Row::PoliceMove,
    }
}

#[derive(Clone, Copy)]
enum Gesture {
    Slider(Row),
    Position(Channel, [i32; 2]),
}

#[derive(Default)]
pub(super) struct Ui {
    nav: Nav,
    gesture: Option<Gesture>,
    pub dirty: bool,
    save_error: bool,
    paint_cache: Option<PaintCache>,
}

impl Ui {
    pub fn reset_paint(&mut self) {
        self.paint_cache = None;
    }
}

pub(super) struct Frame<'a> {
    pub window: HWND,
    pub client: [i32; 2],
    pub layout: Layout,
    pub sample: Option<([i32; 2], [i32; 2])>,
    pub limits: [f32; 4], // Legacy size, opacity, outline and shadow.
    pub store: &'a Store,
}

fn slide(row: Row, settings: Settings, limits: [f32; 4]) -> Option<(f32, f32, f32, f32)> {
    if row == Row::Minimum {
        return Some((f32::from(settings.minimum), 0.0, 3000.0, 100.0));
    }
    let channel = row.channel()?;
    Some(match row {
        Row::PodcastSize | Row::PoliceSize => (
            settings.channel_size(channel).unwrap_or(limits[0]),
            0.5,
            10.0,
            0.1,
        ),
        Row::PodcastOpacity | Row::PoliceOpacity => (
            f32::from(settings.channel_opacity(channel).unwrap_or(limits[1] as u8)),
            0.0,
            255.0,
            5.0,
        ),
        Row::PodcastOutline | Row::PoliceOutline => (
            settings.channel_outline(channel).unwrap_or(limits[2]),
            0.0,
            1.0,
            0.01,
        ),
        Row::PodcastShadow | Row::PoliceShadow => (
            settings.channel_shadow(channel).unwrap_or(limits[3]),
            0.0,
            1.0,
            0.01,
        ),
        _ => return None,
    })
}

fn set_slide(row: Row, settings: &mut Settings, value: f32) {
    if let Some(channel) = row.channel() {
        let cs = settings.channel_style_mut(channel);
        match row {
            Row::PodcastSize | Row::PoliceSize => {
                cs.size = Some((value * 10.0).round() / 10.0)
            }
            Row::PodcastOpacity | Row::PoliceOpacity => cs.opacity = Some(value.round() as u8),
            Row::PodcastOutline | Row::PoliceOutline => {
                cs.outline = Some((value * 100.0).round() / 100.0)
            }
            Row::PodcastShadow | Row::PoliceShadow => {
                cs.shadow = Some((value * 100.0).round() / 100.0)
            }
            _ => {}
        }
        return;
    }
    if row == Row::Minimum {
        settings.minimum = (value / 100.0).round() as u16 * 100;
    }
}

fn is_segmented(row: Row) -> bool {
    matches!(
        row,
        Row::Anchor | Row::Names | Row::YieldPodcast | Row::YieldPolice | Row::MenuLanguage
    )
}

fn choice_len(row: Row) -> usize {
    if row == Row::Anchor { 4 } else { 3 }
}

fn choice_index(row: Row, settings: Settings) -> usize {
    match row {
        Row::Anchor => settings.anchor.index(),
        Row::Names => match settings.names {
            None => 0,
            Some(true) => 1,
            Some(false) => 2,
        },
        Row::YieldPodcast => settings.yield_podcast as usize,
        Row::YieldPolice => settings.yield_police as usize,
        Row::MenuLanguage => settings.menu_language as usize,
        Row::Language => usize::from(settings.english),
        _ => 0,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct SegmentItem {
    pub text: String,
    /// Logical inner box (the highlighted pill) of this option.
    pub inner: [i32; 4],
}

/// A segmented control measured from its real GDI text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct SegmentPlan {
    pub outer: [i32; 4],
    pub items: Vec<SegmentItem>,
    pub active: usize,
    /// Only the active option is shown between arrows when even the short
    /// labels do not fit the available column.
    pub cycle: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SegmentHit {
    Option(usize),
    Step(i32),
}

impl SegmentPlan {
    pub(super) fn hit(&self, lx: i32) -> Option<SegmentHit> {
        if lx < self.outer[0] || lx >= self.outer[0] + self.outer[2] {
            return None;
        }
        if self.cycle {
            let mid = self.outer[0] + self.outer[2] / 2;
            return Some(SegmentHit::Step(if lx < mid { -1 } else { 1 }));
        }
        let mut x = self.outer[0];
        for (i, item) in self.items.iter().enumerate() {
            let width = item.inner[2] + 2 * SEGMENT_INSET;
            if lx < x + width || i + 1 == self.items.len() {
                return Some(SegmentHit::Option(i));
            }
            x += width;
        }
        None
    }
}

fn set_choice(row: Row, index: usize, settings: &mut Settings) {
    match row {
        Row::Anchor => {
            settings.anchor = match index % 4 {
                1 => Anchor::Podcast,
                2 => Anchor::Policia,
                3 => Anchor::Ninguno,
                _ => Anchor::Todos,
            }
        }
        Row::Names => {
            settings.names = match index % 3 {
                1 => Some(true),
                2 => Some(false),
                _ => None,
            }
        }
        Row::YieldPodcast => {
            settings.yield_podcast = match index % 3 {
                1 => YieldMode::Hide,
                2 => YieldMode::Nothing,
                _ => YieldMode::Move,
            }
        }
        Row::YieldPolice => {
            settings.yield_police = match index % 3 {
                1 => YieldMode::Hide,
                2 => YieldMode::Nothing,
                _ => YieldMode::Move,
            }
        }
        Row::MenuLanguage => {
            settings.menu_language = match index % 3 {
                1 => MenuLanguage::Spanish,
                2 => MenuLanguage::English,
                _ => MenuLanguage::Auto,
            }
        }
        _ => {}
    }
}

impl Ui {
    pub fn select(&mut self, row: Row) {
        self.nav.row = row;
    }

    fn save(&mut self, frame: &Frame<'_>, settings: Settings, row: Row) {
        self.save_error = match frame.store.save(settings, row) {
            Ok(()) => false,
            Err(e) => {
                tracing::warn!(%e, ?row, "radio-subs: no pude guardar el ajuste");
                true
            }
        };
        // Apply in memory even if the user's folder is read-only; surface the failure.
        settings.publish();
        if row == Row::Language {
            menu::LANGUAGE_ERROR.store(false, std::sync::atomic::Ordering::Relaxed);
            menu::LANGUAGE_REQUEST.store(
                if settings.english { 2 } else { 1 },
                std::sync::atomic::Ordering::Release,
            );
        }
        self.dirty = true;
    }

    pub fn finish_gesture(&mut self, frame: &Frame<'_>, settings: Settings) {
        if let Some(gesture) = self.gesture.take() {
            self.save(
                frame,
                settings,
                match gesture {
                    Gesture::Position(channel, _) => move_row(channel),
                    Gesture::Slider(row) => row,
                },
            );
            // SAFETY: this is the thread which set capture for the gesture.
            let _ = unsafe { ReleaseCapture() };
        }
    }

    fn drag(&mut self, xy: [i32; 2], frame: &Frame<'_>, settings: &mut Settings) {
        match self.gesture {
            Some(Gesture::Position(channel, [dx, dy])) => {
                let position = menu::fraction([xy[0] + dx, xy[1] + dy], frame.client);
                let cs = settings.channel_style_mut(channel);
                cs.position = Some(position);
                cs.position_set = true;
            }
            Some(Gesture::Slider(row)) => {
                if let Some((_, min, max, _)) = slide(row, *settings, frame.limits) {
                    let [x, _] = frame.layout.local(xy);
                    set_slide(
                        row,
                        settings,
                        min + (max - min)
                            * ((x - SLIDER_X) as f32 / SLIDER_W as f32).clamp(0.0, 1.0),
                    );
                }
            }
            None => return,
        }
        self.dirty = true;
    }

    fn adjust(&mut self, direction: i32, settings: &mut Settings, frame: &Frame<'_>) {
        let row = self.nav.row;
        if !row.enabled(settings.anchor) {
            return;
        }
        if let Some((value, min, max, step)) = slide(row, *settings, frame.limits) {
            set_slide(
                row,
                settings,
                (value + step * direction as f32).clamp(min, max),
            );
        } else if is_segmented(row) {
            match row {
                Row::YieldPodcast => settings.yield_podcast = settings.yield_podcast.cycle(direction),
                Row::YieldPolice => settings.yield_police = settings.yield_police.cycle(direction),
                Row::MenuLanguage => settings.menu_language = settings.menu_language.cycle(direction),
                _ => {
                    let len = choice_len(row) as i32;
                    let next =
                        (choice_index(row, *settings) as i32 + direction).rem_euclid(len) as usize;
                    set_choice(row, next, settings);
                }
            }
        } else {
            match row {
                Row::Podcasts => settings.podcasts = !settings.podcasts,
                Row::Police => settings.police = !settings.police,
                Row::Language => settings.english = !settings.english,
                _ => return,
            }
        }
        self.save(frame, *settings, row);
    }

    fn confirm(&mut self, settings: &mut Settings, frame: &Frame<'_>) -> bool {
        let row = self.nav.row;
        self.dirty = true;
        match row {
            Row::PodcastReset | Row::PoliceReset => {
                if let Some(channel) = row.channel() {
                    let cs = settings.channel_style_mut(channel);
                    cs.position = None;
                    cs.position_set = true;
                }
                self.save(frame, *settings, row);
            }
            Row::Close => return self.nav.activate(),
            row if row.is_move() => return self.nav.activate(),
            _ if slide(row, *settings, frame.limits).is_none() => self.adjust(1, settings, frame),
            _ => {}
        }
        false
    }

    fn move_input(&mut self, event: Input, settings: &mut Settings, frame: &Frame<'_>) -> bool {
        let movement = match event {
            Input::Up => [0, -1],
            Input::Down => [0, 1],
            Input::Left => [-1, 0],
            Input::Right => [1, 0],
            Input::Confirm | Input::Back => {
                self.finish_gesture(frame, *settings);
                self.nav.back();
                self.dirty = true;
                return false;
            }
            _ => return false,
        };
        let Some((top, size)) = frame.sample else {
            return false;
        };
        let channel = self.nav.row.channel().unwrap_or_else(|| settings.preview_channel());
        let center =
            std::array::from_fn(|i| top[i] + size[i] / 2 + movement[i] * frame.layout.px(16));
        let cs = settings.channel_style_mut(channel);
        cs.position = Some(menu::fraction(center, frame.client));
        cs.position_set = true;
        self.save(frame, *settings, move_row(channel));
        false
    }

    pub fn event(&mut self, input: Input, settings: &mut Settings, frame: &Frame<'_>) -> bool {
        match input {
            Input::Press(xy) => {
                let [lx, ly] = frame.layout.local(xy);
                if self.nav.moving {
                    if (0..MOVING_W).contains(&lx) && (0..MOVING_H).contains(&ly) {
                        return self.move_input(Input::Confirm, settings, frame);
                    }
                } else if let Some(row) = row_at(frame.layout, xy, settings.anchor) {
                    if !row.enabled(settings.anchor) {
                        return false;
                    }
                    self.select(row);
                    self.dirty = true;
                    if slide(row, *settings, frame.limits).is_some() {
                        if (SLIDER_X..=SLIDER_X + SLIDER_W).contains(&lx) {
                            self.gesture = Some(Gesture::Slider(row));
                        }
                    } else if is_segmented(row) {
                        let hit = self.paint_cache.as_ref().and_then(|cache| {
                            cache
                                .segment_plan_for(row, settings.menu_english(), *settings, 0)
                                .and_then(|plan| plan.hit(lx))
                        });
                        if let Some(hit) = hit {
                            match hit {
                                SegmentHit::Option(index) => {
                                    set_choice(row, index, settings);
                                    self.save(frame, *settings, row);
                                }
                                SegmentHit::Step(step) => self.adjust(step, settings, frame),
                            }
                        } else {
                            return self.confirm(settings, frame);
                        }
                    } else {
                        return self.confirm(settings, frame);
                    }
                }
                if !self.nav.moving && row_at(frame.layout, xy, settings.anchor).is_some() {
                    return false;
                }
                if let Some((top, size)) = frame.sample {
                    let inside = (0..2).all(|i| (top[i]..top[i] + size[i]).contains(&xy[i]));
                    if inside || self.nav.moving {
                        let offset = std::array::from_fn(|i| top[i] + size[i] / 2 - xy[i]);
                        let channel =
                            self.nav.row.channel().unwrap_or_else(|| settings.preview_channel());
                        self.gesture = Some(Gesture::Position(
                            channel,
                            if inside { offset } else { [0; 2] },
                        ));
                        unsafe {
                            SetCapture(frame.window);
                        }
                        if !inside {
                            self.drag(xy, frame, settings);
                        }
                        return false;
                    }
                }
                if self.gesture.is_some() {
                    unsafe {
                        SetCapture(frame.window);
                    }
                    self.drag(xy, frame, settings);
                }
            }
            Input::Drag(xy) => self.drag(xy, frame, settings),
            Input::Release(xy) => {
                if matches!(self.gesture, Some(Gesture::Slider(_))) {
                    self.drag(xy, frame, settings);
                }
                self.finish_gesture(frame, *settings);
            }
            Input::CancelDrag => self.finish_gesture(frame, *settings),
            _ if self.nav.moving => return self.move_input(input, settings, frame),
            Input::Up | Input::Down => {
                self.nav.step(
                    if matches!(input, Input::Up) { -1 } else { 1 },
                    settings.anchor,
                );
                self.select(self.nav.row);
                self.dirty = true;
            }
            Input::Left | Input::Right => self.adjust(
                if matches!(input, Input::Left) { -1 } else { 1 },
                settings,
                frame,
            ),
            Input::Confirm => return self.confirm(settings, frame),
            Input::Back => return self.nav.back(),
        }
        false
    }
}

// ---- GDI resources (created once per scale, released when the menu closes) --

// Per-thread live object counter: lets tests prove every created font, brush
// and pen is released and that repaints reuse them.
thread_local! {
    static GDI_LIVE: Cell<i32> = const { Cell::new(0) };
}

#[cfg(test)]
pub(super) fn gdi_live() -> i32 {
    GDI_LIVE.with(|c| c.get())
}

fn gdi_note(delta: i32) {
    GDI_LIVE.with(|c| c.set(c.get() + delta));
}

fn colorref([r, g, b]: [u8; 3]) -> COLORREF {
    COLORREF(u32::from(r) | (u32::from(g) << 8) | (u32::from(b) << 16))
}

// Palette (BGRA on the DIB is written by GDI; RGB values here): tropical
// night after the neon-lit Vice City references — dark petrol base, turquoise
// primary, pearl rose secondary, gold trims and bone ink; see docs/menu.md.
const PALETTE: [[u8; 3]; 49] = [
    [15, 29, 36],    // 0 panel base #0F1D24
    [138, 110, 54],  // 1 panel edge, antique gold #8A6E36
    [22, 40, 50],    // 2 row alt #162832
    [58, 58, 78],    // 3 selected pill mid #3A3A4E
    [201, 162, 74],  // 4 gold trim / pill edge #C9A24A
    [79, 214, 200],  // 5 accent turquoise #4FD6C8
    [22, 81, 79],    // 6 accent dim #16514F
    [42, 70, 80],    // 7 track #2A4650
    [245, 240, 228], // 8 knob / bone #F5F0E4
    [10, 22, 28],    // 9 preview background #0A161C
    [124, 101, 52],  // 10 preview edge #7C6534
    [107, 86, 43],   // 11 line #6B562B
    [26, 48, 56],    // 12 switch off #1A3038
    [242, 193, 78],  // 13 gold speaker #F2C14E (estilo.ini color_hablante)
    [228, 143, 191], // 14 section pearl rose #E48FBF
    [6, 33, 31],     // 15 dark text on accent #06211F
    [246, 173, 151], // 16 warning #F6AD97
    [19, 38, 47],    // 17 segmented background #13262F
    [172, 195, 198], // 18 muted text #ACC3C6
    [134, 162, 168], // 19 faint text #86A2A8
    [245, 240, 228], // 20 ink (bone) #F5F0E4
    [30, 78, 86],    // 21 selected pill teal end #1E4E56
    [90, 41, 74],    // 22 selected pill rose end #5A294A
    [124, 147, 166], // 23 selected sheen #7C93A6
    [39, 43, 71],    // 24 header gradient 0/8 #272B47
    [36, 41, 66],    // 25 header gradient 1/8 #242942
    [32, 39, 61],    // 26 header gradient 2/8 #20273D
    [29, 37, 56],    // 27 header gradient 3/8 #1D2538
    [26, 35, 51],    // 28 header gradient 4/8 #1A2333
    [22, 33, 46],    // 29 header gradient 5/8 #16212E
    [19, 31, 41],    // 30 header gradient 6/8 #131F29
    [15, 29, 36],    // 31 header gradient 7/8 #0F1D24
    [60, 95, 107],   // 32 switch off edge #3C5F6B
    // 33..40 selected pill gradient, teal -> pearl rose at low intensity.
    [30, 78, 86], [39, 73, 84], [47, 67, 83], [56, 62, 81],
    [64, 57, 79], [73, 52, 77], [81, 46, 76], [90, 41, 74],
    // 41..48 slider fill gradient, turquoise -> pearl rose.
    [79, 214, 200], [100, 204, 199], [122, 194, 197], [143, 184, 196],
    [164, 173, 195], [185, 163, 194], [207, 153, 192], [228, 143, 191],
];
pub(super) const C_PANEL: usize = 0;
const C_PANEL_EDGE: usize = 1;
const C_ROW_ALT: usize = 2;
const C_ROW_SEL: usize = 3;
pub(super) const C_TRIM: usize = 4;
const C_ACCENT: usize = 5;
const C_ACCENT_DIM: usize = 6;
const C_TRACK: usize = 7;
const C_KNOB: usize = 8;
const C_PREVIEW_BG: usize = 9;
const C_PREVIEW_EDGE: usize = 10;
const C_LINE: usize = 11;
const C_OFF: usize = 12;
const C_GOLD: usize = 13;
const C_SECTION: usize = 14;
const C_DARK_TEXT: usize = 15;
const C_WARN: usize = 16;
const C_SEG_BG: usize = 17;
const C_MUTED: usize = 18;
const C_FAINT: usize = 19;
const C_INK: usize = 20;
const C_SHEEN: usize = 23;
const C_SWITCH_EDGE: usize = 32;
const C_HEADER_GRADIENT: usize = 24;
const HEADER_BANDS: usize = 8;
const HEADER_BAND_H: i32 = 12;
const C_PILL_BANDS: usize = 33;
const C_SLIDER_BANDS: usize = 41;
const GRADIENT_BANDS: usize = 8;

#[cfg(test)]
pub(super) fn palette_color(index: usize) -> [u8; 3] {
    PALETTE[index]
}

/// Speaker label for the floating subtitle preview, in the menu's language.
pub(super) fn preview_speaker(english: bool) -> &'static str {
    label(english, 43)
}
/// Translucency of the panel body (0-255), close to the game's pause panel (0.96).
pub(super) const PANEL_ALPHA: u8 = 244;

const INK: [u8; 3] = PALETTE[C_INK];
const MUTED: [u8; 3] = PALETTE[C_MUTED];
const FAINT: [u8; 3] = PALETTE[C_FAINT];
const ACCENT: [u8; 3] = PALETTE[C_ACCENT];
const SECTION: [u8; 3] = PALETTE[C_SECTION];
const GOLD: [u8; 3] = PALETTE[C_GOLD];
const DARK_TEXT: [u8; 3] = PALETTE[C_DARK_TEXT];
const WARN: [u8; 3] = PALETTE[C_WARN];

struct Fonts {
    eyebrow: HFONT,
    title: HFONT,
    section: HFONT,
    label: HFONT,
    bold: HFONT,
    small: HFONT,
    value: HFONT,
    chip: HFONT,
    name: HFONT,
    body: HFONT,
    badge: HFONT,
    desc: HFONT,
}

struct PaintCache {
    dc: HDC,
    layout: Layout,
    scale: f32,
    fonts: Fonts,
    brushes: Vec<HBRUSH>,
    pens: Vec<HPEN>,
    previous: HGDIOBJ,
    #[cfg(test)]
    record: RefCell<Vec<DrawnText>>,
}

#[cfg(test)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct DrawnText {
    pub text: String,
    /// Screen-pixel box the text must stay inside: left, top, right, bottom.
    pub container: [i32; 4],
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

#[cfg(test)]
impl DrawnText {
    pub(super) fn bbox(&self) -> [i32; 4] {
        [self.x, self.y, self.x + self.w, self.y + self.h]
    }
}

impl PaintCache {
    fn new(dc: HDC, layout: Layout) -> Self {
        let font = |size: i32, weight: i32| -> HFONT {
            let handle = unsafe {
                CreateFontW(
                    -layout.px(size).max(1),
                    0,
                    0,
                    0,
                    weight,
                    0,
                    0,
                    0,
                    DEFAULT_CHARSET,
                    OUT_DEFAULT_PRECIS,
                    CLIP_DEFAULT_PRECIS,
                    CLEARTYPE_QUALITY,
                    0,
                    w!("Segoe UI"),
                )
            };
            if !handle.is_invalid() {
                gdi_note(1);
            }
            handle
        };
        let fonts = Fonts {
            eyebrow: font(11, 650),
            title: font(27, 700),
            section: font(11, 650),
            label: font(16, 500),
            bold: font(16, 650),
            small: font(12, 400),
            value: font(13, 600),
            chip: font(12, 600),
            name: font(13, 650),
            body: font(17, 500),
            badge: font(14, 700),
            desc: font(13, 500),
        };
        let pen_width = layout.px(1).max(1);
        let mut brushes = Vec::with_capacity(PALETTE.len());
        let mut pens = Vec::with_capacity(PALETTE.len());
        for &color in &PALETTE {
            let brush = unsafe { CreateSolidBrush(colorref(color)) };
            if !brush.is_invalid() {
                gdi_note(1);
            }
            brushes.push(brush);
            let pen = unsafe { CreatePen(PS_SOLID, pen_width, colorref(color)) };
            if !pen.is_invalid() {
                gdi_note(1);
            }
            pens.push(pen);
        }
        let previous = unsafe {
            let prev = SelectObject(dc, fonts.label.into());
            SetBkMode(dc, TRANSPARENT);
            prev
        };
        Self {
            dc,
            layout,
            scale: layout.scale,
            fonts,
            brushes,
            pens,
            previous,
            #[cfg(test)]
            record: RefCell::new(Vec::new()),
        }
    }

    /// Real GDI text width in logical panel units, rounded up.
    fn text_width(&self, text: &str, font: HFONT) -> i32 {
        let (width, _) = self.measure_px(text, font);
        (width as f32 / self.layout.scale).ceil() as i32
    }

    /// Lays out a segmented control from the measured width of each label:
    /// each segment gets its text width plus padding. If the labels do not
    /// fit the default control column, the control grows to the left without
    /// crossing the row label; if even the optional short labels do not fit,
    /// the control degrades to a `◀ active ▶` cycle.
    fn segment_plan(
        &self,
        options: &[&'static str],
        short: Option<&[&'static str]>,
        active: usize,
        row_label: &str,
        min_total: i32,
        y: i32,
    ) -> SegmentPlan {
        let needed = |list: &[&'static str]| -> Vec<i32> {
            list.iter()
                .map(|text| {
                    self.text_width(text, self.fonts.chip)
                        + 2 * (SEGMENT_PAD + SEGMENT_INSET)
                })
                .collect()
        };
        let sum = |values: &[i32]| -> i32 { values.iter().sum() };
        let label_right = ROW_X + 18 + self.text_width(row_label, self.fonts.bold);
        let left_limit = label_right + LABEL_GAP;
        let max_total = (SEG_RIGHT - left_limit).max(0);

        let mut labels: Vec<&'static str> = options.to_vec();
        let mut widths = needed(&labels);
        let mut total = sum(&widths);
        if total > max_total
            && let Some(short) = short
        {
            let short_widths = needed(short);
            let short_total = sum(&short_widths);
            if short_total <= max_total {
                labels = short.to_vec();
                widths = short_widths;
                total = short_total;
            }
        }
        if total > max_total {
            // Last resort: show only the active option between arrows.
            let text = format!(
                "◀ {} ▶",
                labels.get(active).copied().unwrap_or_default()
            );
            let width = (self.text_width(&text, self.fonts.chip)
                + 2 * (SEGMENT_PAD + SEGMENT_INSET))
                .min(SEG_W)
                .min(SEG_RIGHT - left_limit)
                .max(2 * SEGMENT_INSET + 2);
            let x = SEG_RIGHT - width;
            return SegmentPlan {
                outer: [x, y + 3, width, 26],
                items: vec![SegmentItem {
                    text,
                    inner: [
                        x + SEGMENT_INSET,
                        y + 5,
                        (width - 2 * SEGMENT_INSET).max(1),
                        22,
                    ],
                }],
                active,
                cycle: true,
            };
        }
        // Fill the default column when the natural width is smaller, sharing
        // the extra space evenly so every label keeps at least its padding.
        let target = total.max(min_total).min(max_total.max(total));
        let extra = target - total;
        let count = widths.len().max(1) as i32;
        let mut final_widths = widths.clone();
        for (i, width) in final_widths.iter_mut().enumerate() {
            *width += extra / count
                + if (i as i32) < extra % count { 1 } else { 0 };
        }
        let start = SEG_RIGHT - target;
        let mut items = Vec::with_capacity(labels.len());
        let mut cursor = start;
        for (text, width) in labels.iter().zip(&final_widths) {
            let inner_width = (*width - 2 * SEGMENT_INSET).max(1);
            items.push(SegmentItem {
                text: (*text).to_string(),
                inner: [cursor + SEGMENT_INSET, y + 5, inner_width, 22],
            });
            cursor += *width;
        }
        SegmentPlan {
            outer: [start, y + 3, target, 26],
            items,
            active,
            cycle: false,
        }
    }

    fn segment_plan_for(
        &self,
        row: Row,
        english: bool,
        settings: Settings,
        y: i32,
    ) -> Option<SegmentPlan> {
        let t = |i| label(english, i);
        let active = choice_index(row, settings);
        let (options, short, min_total): (Vec<&'static str>, Option<Vec<&'static str>>, i32) =
            match row {
                Row::Anchor => (
                    vec![t(62), t(63), t(64), t(65)],
                    Some(vec![t(63), t(35), t(36), t(65)]),
                    SEG_W,
                ),
                Row::Names => (vec![t(25), t(23), t(24)], None, SEG_W),
                Row::YieldPodcast | Row::YieldPolice => (vec![t(30), t(31), t(32)], None, SEG_W),
                Row::MenuLanguage => (vec![t(39), t(40), t(41)], None, SEG_W),
                Row::Language => (vec!["ES", "EN"], None, 144),
                _ => return None,
            };
        Some(self.segment_plan(
            &options,
            short.as_deref(),
            active,
            t(row_label(row)),
            min_total,
            y,
        ))
    }

    #[cfg(test)]
    fn clear_record(&self) {
        self.record.borrow_mut().clear();
    }

    #[cfg(test)]
    fn take_record(&self) -> Vec<DrawnText> {
        std::mem::take(&mut *self.record.borrow_mut())
    }

    #[cfg(test)]
    fn record_text(&self, container: RECT, x: i32, y: i32, text: &str, font: HFONT) {
        let (w, h) = self.measure_px(text, font);
        self.record.borrow_mut().push(DrawnText {
            text: text.to_owned(),
            container: [container.left, container.top, container.right, container.bottom],
            x,
            y,
            w,
            h,
        });
    }

    fn fill(&self, rect: RECT, color: usize) {
        unsafe {
            FillRect(self.dc, &rect, self.brushes[color]);
        }
    }

    fn round(&self, rect: RECT, radius: i32, brush: usize, pen: usize) {
        unsafe {
            let old_brush = SelectObject(self.dc, self.brushes[brush].into());
            let old_pen = SelectObject(self.dc, self.pens[pen].into());
            let _ = RoundRect(
                self.dc,
                rect.left,
                rect.top,
                rect.right,
                rect.bottom,
                radius.max(1),
                radius.max(1),
            );
            let _ = SelectObject(self.dc, old_brush);
            let _ = SelectObject(self.dc, old_pen);
        }
    }

    /// Pen-only rounded outline (stock hollow brush, no GDI object created).
    fn outline(&self, rect: RECT, radius: i32, pen: usize) {
        unsafe {
            let old_brush = SelectObject(self.dc, GetStockObject(NULL_BRUSH));
            let old_pen = SelectObject(self.dc, self.pens[pen].into());
            let _ = RoundRect(
                self.dc,
                rect.left,
                rect.top,
                rect.right,
                rect.bottom,
                radius.max(1),
                radius.max(1),
            );
            let _ = SelectObject(self.dc, old_brush);
            let _ = SelectObject(self.dc, old_pen);
        }
    }

    fn ellipse(&self, rect: RECT, brush: usize, pen: usize) {
        unsafe {
            let old_brush = SelectObject(self.dc, self.brushes[brush].into());
            let old_pen = SelectObject(self.dc, self.pens[pen].into());
            let _ = Ellipse(self.dc, rect.left, rect.top, rect.right, rect.bottom);
            let _ = SelectObject(self.dc, old_brush);
            let _ = SelectObject(self.dc, old_pen);
        }
    }

    /// Horizontal multi-band gradient in logical units inside a rounded bar,
    /// using the prebuilt solid palette brushes (no new GDI objects, no
    /// animation). `bands` is the first palette index of the gradient run
    /// (`GRADIENT_BANDS` entries, low-intensity pill or slider fill).
    fn gradient_fill(&self, x: i32, y: i32, w: i32, h: i32, radius: i32, bands: usize) {
        if w <= 0 || h <= 0 {
            return;
        }
        let l = self.layout;
        let r = radius.max(1).min(w / 2).min(h / 2);
        if w <= 4 * r {
            self.round(l.rect(x, y, w, h), l.px(r), bands, bands);
            return;
        }
        // Rounded base in the middle tone so no background peeks at the caps.
        self.round(l.rect(x, y, w, h), l.px(r), bands + GRADIENT_BANDS / 2, bands + GRADIENT_BANDS / 2);
        // Straight middle: strips are full height between the two corner arcs.
        let inner_x = x + r;
        let inner_w = w - 2 * r;
        for i in 0..GRADIENT_BANDS {
            let x0 = inner_x + (inner_w as f32 * i as f32 / GRADIENT_BANDS as f32).round() as i32;
            let x1 =
                inner_x + (inner_w as f32 * (i + 1) as f32 / GRADIENT_BANDS as f32).round() as i32;
            if x1 > x0 {
                self.fill(l.rect(x0, y, x1 - x0, h), bands + i);
            }
        }
        // End caps: rounded blobs in the first/last band colour.
        let cap = 2 * r;
        self.round(l.rect(x, y, cap, h), l.px(r), bands, bands);
        self.round(
            l.rect(x + w - cap, y, cap, h),
            l.px(r),
            bands + GRADIENT_BANDS - 1,
            bands + GRADIENT_BANDS - 1,
        );
    }

    fn text_px(&self, x: i32, y: i32, text: &str, color: [u8; 3], font: HFONT) {
        unsafe {
            SelectObject(self.dc, font.into());
            SetTextColor(self.dc, colorref(color));
            let _ = TextOutW(self.dc, x, y, &text.encode_utf16().collect::<Vec<_>>());
        }
    }

    #[cfg_attr(not(test), allow(unused_variables))]
    fn text_px_in(&self, container: RECT, x: i32, y: i32, text: &str, color: [u8; 3], font: HFONT) {
        self.text_px(x, y, text, color, font);
        #[cfg(test)]
        self.record_text(container, x, y, text, font);
    }

    /// Draws left-aligned text at a logical position and records it against
    /// `container` (logical box) so tests can prove it stays inside.
    #[cfg_attr(not(test), allow(unused_variables))]
    fn text_in(&self, container: [i32; 4], x: i32, y: i32, text: &str, color: [u8; 3], font: HFONT) {
        let l = self.layout;
        let px = l.left + l.px(x);
        let py = l.top + l.px(y);
        self.text_px(px, py, text, color, font);
        #[cfg(test)]
        self.record_text(
            l.rect(container[0], container[1], container[2], container[3]),
            px,
            py,
            text,
            font,
        );
    }

    fn measure_px(&self, text: &str, font: HFONT) -> (i32, i32) {
        unsafe {
            SelectObject(self.dc, font.into());
            let mut size = SIZE::default();
            let _ = GetTextExtentPoint32W(self.dc, &text.encode_utf16().collect::<Vec<_>>()[..], &mut size);
            (size.cx, size.cy)
        }
    }

    #[cfg_attr(not(test), allow(unused_variables))]
    fn text_right_in(&self, container: [i32; 4], right: i32, y: i32, text: &str, color: [u8; 3], font: HFONT) {
        let (width, _) = self.measure_px(text, font);
        let l = self.layout;
        let x = l.left + l.px(right) - width;
        let py = l.top + l.px(y);
        self.text_px(x, py, text, color, font);
        #[cfg(test)]
        self.record_text(
            l.rect(container[0], container[1], container[2], container[3]),
            x,
            py,
            text,
            font,
        );
    }

    fn text_center(&self, rect: RECT, text: &str, color: [u8; 3], font: HFONT) {
        let (tw, th) = self.measure_px(text, font);
        let x = rect.left + (rect.right - rect.left - tw) / 2;
        let y = rect.top + (rect.bottom - rect.top - th) / 2;
        self.text_px(x, y, text, color, font);
        #[cfg(test)]
        self.record_text(rect, x, y, text, font);
    }

    /// Small rounded keycap/pill aligned to the right gutter of a row.
    fn key_pill(&self, right: i32, y: i32, width: i32, text: &str, color: [u8; 3], font: HFONT) {
        let l = self.layout;
        let rect = l.rect(right - width, y + 3, width, 26);
        self.round(rect, l.px(13), C_SEG_BG, C_TRACK);
        self.text_center(rect, text, color, font);
    }

    fn draw_header_fade(&self, width: i32) {
        let l = self.layout;
        for i in 0..HEADER_BANDS {
            self.fill(
                l.rect(0, i as i32 * HEADER_BAND_H, width, HEADER_BAND_H),
                C_HEADER_GRADIENT + i,
            );
        }
    }

    fn draw_moving(&self, settings: Settings) {
        let english = settings.menu_english();
        let t = |i| label(english, i);
        let l = self.layout;
        let width = MOVING_W - 22 - 12;
        self.fill(l.rect(0, 0, MOVING_W, MOVING_H), C_PANEL);
        self.draw_header_fade(MOVING_W);
        self.fill(l.rect(0, 0, MOVING_W, 3), C_TRIM);
        self.text_in([22, 16, width, 16], 22, 16, t(15), ACCENT, self.fonts.eyebrow);
        self.text_in([22, 34, width, 34], 22, 34, t(12), INK, self.fonts.title);
        self.text_in([22, 78, width, 16], 22, 78, t(19), MUTED, self.fonts.small);
        self.text_in([22, 98, width, 16], 22, 98, t(20), MUTED, self.fonts.small);
    }

    fn draw_panel(
        &self,
        settings: Settings,
        limits: [f32; 4],
        selected: Row,
        save_error: bool,
    ) {
        let english = settings.menu_english();
        let t = |i| label(english, i);
        let l = self.layout;
        let geometry = group_geometry(settings.anchor);
        let panel_h = geometry.height;
        self.round(
            l.rect(0, 0, PANEL_W, panel_h),
            l.px(PANEL_RADIUS),
            C_PANEL,
            C_PANEL_EDGE,
        );
        // Subtle night fade (dusky violet into the petrol base) + thin gold trim.
        self.draw_header_fade(PANEL_W);
        self.fill(l.rect(0, 0, PANEL_W, 3), C_TRIM);

        // Header
        let header_w = 640 - 28 - 8;
        self.text_in([28, 18, header_w, 16], 28, 18, t(15), ACCENT, self.fonts.eyebrow);
        self.text_in([28, 36, header_w, 38], 28, 36, t(16), INK, self.fonts.title);
        self.text_in([28, 76, header_w, 18], 28, 76, t(44), MUTED, self.fonts.small);
        let key = format!("F{}", settings.key - 0x6f);
        let badge = l.rect(640, 22, 56, 30);
        self.round(badge, l.px(15), C_ACCENT_DIM, C_TRIM);
        self.text_center(badge, &key, INK, self.fonts.badge);

        // Integrated subtitle preview card
        let card = l.rect(PREVIEW_X, PREVIEW_Y, PREVIEW_W, PREVIEW_H);
        self.round(card, l.px(12), C_PREVIEW_BG, C_PREVIEW_EDGE);
        let preview_w = PREVIEW_W - 2 * 16;
        self.text_in(
            [PREVIEW_X + 16, PREVIEW_Y + 10, preview_w, 16],
            PREVIEW_X + 16,
            PREVIEW_Y + 10,
            t(42),
            SECTION,
            self.fonts.eyebrow,
        );
        let speaker = format!("{}:", t(43));
        let sx = PREVIEW_X + 16;
        let (sw, _) = self.measure_px(&speaker, self.fonts.name);
        let speaker_w = (sw as f32 / l.scale).ceil() as i32;
        self.text_in(
            [sx, PREVIEW_Y + 32, speaker_w.max(1), 18],
            sx,
            PREVIEW_Y + 32,
            &speaker,
            GOLD,
            self.fonts.name,
        );
        let body_x_px = l.left + l.px(sx) + sw + l.px(10);
        let body_y_px = l.top + l.px(PREVIEW_Y + 30);
        let body_right_px = l.left + l.px(PREVIEW_X + PREVIEW_W - 16);
        self.text_px_in(
            RECT {
                left: body_x_px,
                top: l.top + l.px(PREVIEW_Y + 30),
                right: body_right_px,
                bottom: l.top + l.px(PREVIEW_Y + 56),
            },
            body_x_px,
            body_y_px,
            t(27),
            INK,
            self.fonts.body,
        );

        // Sections and rows (dynamic: own rows exist only while unanchored)
        let mut index = 0usize;
        for (section_label, header, rows) in geometry.groups {
            let title = t(section_label);
            self.round(
                l.rect(28, header[1] + 8, 6, 6),
                l.px(2),
                C_ACCENT,
                C_ACCENT,
            );
            self.text_in(
                [ROW_X, header[1], ROW_W, SECTION_H],
                40,
                header[1] + 3,
                title,
                SECTION,
                self.fonts.section,
            );
            let (tw, _) = self.measure_px(title, self.fonts.section);
            let line_x = 40 + (tw as f32 / l.scale).ceil() as i32 + 12;
            if line_x < 690 {
                self.fill(l.rect(line_x, header[1] + 11, 696 - line_x, 1), C_LINE);
            }
            for (row, rect) in rows {
                if !row.visible(settings.anchor) {
                    continue;
                }
                let [x, y, w, h] = rect;
                let is_selected = row == selected;
                let enabled = true;
                if is_selected {
                    // Iridescent pill: subtle teal -> pearl-rose gradient at low
                    // intensity, pearl sheen, fine gold border and turquoise bar.
                    let r = l.px(11);
                    self.round(l.rect(x, y, w, h), r, C_ROW_SEL, C_ROW_SEL);
                    self.gradient_fill(
                        x + 1,
                        y + 1,
                        w - 2,
                        h - 2,
                        11,
                        C_PILL_BANDS,
                    );
                    if w > 36 {
                        self.fill(l.rect(x + 16, y + 2, w - 32, 1), C_SHEEN);
                    }
                    self.outline(l.rect(x, y, w, h), r, C_TRIM);
                    self.round(
                        l.rect(x + 5, y + 7, 4, h - 14),
                        l.px(2),
                        C_ACCENT,
                        C_ACCENT,
                    );
                } else if index % 2 == 1 {
                    self.round(l.rect(x, y, w, h), l.px(7), C_ROW_ALT, C_ROW_ALT);
                }
                let color = if enabled { INK } else { MUTED };
                let font = if is_selected {
                    self.fonts.bold
                } else {
                    self.fonts.label
                };
                let control_left = self.control_left(row, settings, limits, english, y);
                let label_box = [
                    x + 18,
                    y,
                    (control_left - LABEL_GAP - (x + 18)).max(1),
                    h,
                ];
                self.text_in(label_box, x + 18, y + 7, t(row_label(row)), color, font);
                self.draw_control(row, rect, settings, limits, enabled);
                index += 1;
            }
        }

        // Footer: description of the highlighted row, then key/pad hints or an error.
        self.fill(l.rect(24, geometry.footer_line_y, 672, 1), C_LINE);
        let footer_w = 696 - 28;
        self.text_in(
            [28, geometry.help1_y, footer_w, (geometry.help2_y - geometry.help1_y).max(1)],
            28,
            geometry.help1_y,
            t(row_desc(selected)),
            INK,
            self.fonts.desc,
        );
        let language_error =
            menu::LANGUAGE_ERROR.load(std::sync::atomic::Ordering::Relaxed);
        let (text, color) = if save_error {
            (t(21), WARN)
        } else if language_error {
            (t(22), WARN)
        } else if settings.pad {
            (t(18), MUTED)
        } else {
            (t(29), FAINT)
        };
        self.text_in(
            [28, geometry.help2_y, footer_w, (geometry.height - geometry.help2_y - 4).max(1)],
            28,
            geometry.help2_y,
            text,
            color,
            self.fonts.small,
        );
    }

    /// Left edge of the control area, used to bound the row label text.
    fn control_left(
        &self,
        row: Row,
        settings: Settings,
        limits: [f32; 4],
        english: bool,
        y: i32,
    ) -> i32 {
        if slide(row, settings, limits).is_some() {
            SLIDER_X - 8
        } else if row == Row::Language || is_segmented(row) {
            self.segment_plan_for(row, english, settings, y)
                .map_or(SEG_X, |plan| plan.outer[0])
        } else if matches!(row, Row::Podcasts | Row::Police) {
            SWITCH_TEXT_X
        } else {
            SEG_RIGHT - 56
        }
    }

    fn draw_control(
        &self,
        row: Row,
        rect: [i32; 4],
        settings: Settings,
        limits: [f32; 4],
        enabled: bool,
    ) {
        let english = settings.menu_english();
        let t = |i| label(english, i);
        let l = self.layout;
        let y = rect[1];
        if let Some((value, min, max, _)) = slide(row, settings, limits) {
            let progress = ((value - min) / (max - min)).clamp(0.0, 1.0);
            let track = l.rect(SLIDER_X, y + 13, SLIDER_W, 6);
            self.round(track, l.px(3), C_TRACK, C_TRACK);
            if enabled {
                let filled = (progress * SLIDER_W as f32).round() as i32;
                if filled >= 2 {
                    self.gradient_fill(
                        SLIDER_X,
                        y + 13,
                        filled.max(6),
                        6,
                        3,
                        C_SLIDER_BANDS,
                    );
                }
                self.ellipse(l.rect(SLIDER_X + filled - 7, y + 9, 14, 14), C_KNOB, C_ACCENT);
            }
            let value_text = match row {
                _ if !enabled => t(26).to_owned(),
                Row::PodcastOpacity | Row::PoliceOpacity => {
                    format!("{:.0}%", value * 100.0 / 255.0)
                }
                Row::Minimum => format!("{:.1} s", value / 1000.0),
                Row::PodcastSize | Row::PoliceSize => format!("{value:.1}%"),
                _ => format!("{:.0}%", value * 100.0),
            };
            let value_box = [
                SLIDER_X + SLIDER_W + 12,
                y + 6,
                SEG_RIGHT - (SLIDER_X + SLIDER_W + 12),
                22,
            ];
            self.text_right_in(
                value_box,
                SEG_RIGHT,
                y + 8,
                &value_text,
                if enabled { INK } else { MUTED },
                self.fonts.value,
            );
            return;
        }
        match row {
            Row::Podcasts | Row::Police => {
                let on = row == Row::Podcasts && settings.podcasts
                    || row == Row::Police && settings.police;
                self.text_right_in(
                    [SWITCH_TEXT_X, y + 6, SWITCH_TEXT_W, 22],
                    SWITCH_TEXT_X + SWITCH_TEXT_W,
                    y + 8,
                    t(if on { 23 } else { 24 }),
                    if !enabled {
                        MUTED
                    } else if on {
                        ACCENT
                    } else {
                        MUTED
                    },
                    self.fonts.value,
                );
                let (track_color, track_edge, knob_edge) = if !enabled {
                    (C_OFF, C_OFF, C_OFF)
                } else if on {
                    (C_ACCENT, C_ACCENT, C_ACCENT)
                } else {
                    (C_OFF, C_SWITCH_EDGE, C_SWITCH_EDGE)
                };
                let track = l.rect(SWITCH_X, y + 4, SWITCH_W, SWITCH_H);
                self.round(track, l.px(12), track_color, track_edge);
                let kx = if on {
                    SWITCH_X + SWITCH_W - 3 - 18
                } else {
                    SWITCH_X + 3
                };
                self.ellipse(
                    l.rect(kx, y + 7, 18, 18),
                    if enabled { C_KNOB } else { C_MUTED },
                    knob_edge,
                );
            }
            row if is_segmented(row) || row == Row::Language => {
                let Some(plan) = self.segment_plan_for(row, english, settings, y) else {
                    return;
                };
                let outer = l.rect(plan.outer[0], plan.outer[1], plan.outer[2], plan.outer[3]);
                self.round(outer, l.px(13), C_SEG_BG, C_TRACK);
                for (i, item) in plan.items.iter().enumerate() {
                    let seg = l.rect(item.inner[0], item.inner[1], item.inner[2], item.inner[3]);
                    let is_active = !plan.cycle && i == plan.active;
                    if is_active {
                        let (fill, pen) = if enabled {
                            (C_ACCENT, C_ACCENT)
                        } else {
                            (C_OFF, C_OFF)
                        };
                        self.round(seg, l.px(10), fill, pen);
                    }
                    let color = if plan.cycle {
                        if enabled { INK } else { MUTED }
                    } else if is_active {
                        if enabled { DARK_TEXT } else { MUTED }
                    } else if enabled {
                        MUTED
                    } else {
                        FAINT
                    };
                    self.text_center(seg, &item.text, color, self.fonts.chip);
                }
            }
            Row::PodcastMove | Row::PoliceMove => {
                self.key_pill(696, y, 56, "↕", ACCENT, self.fonts.label)
            }
            Row::PodcastReset | Row::PoliceReset => {
                self.key_pill(696, y, 56, "↺", ACCENT, self.fonts.label)
            }
            Row::Close => self.key_pill(696, y, 56, "Esc", MUTED, self.fonts.value),
            _ => {}
        }
    }
}

impl Drop for PaintCache {
    fn drop(&mut self) {
        unsafe {
            let _ = SelectObject(self.dc, self.previous);
        }
        for font in [
            self.fonts.eyebrow,
            self.fonts.title,
            self.fonts.section,
            self.fonts.label,
            self.fonts.bold,
            self.fonts.small,
            self.fonts.value,
            self.fonts.chip,
            self.fonts.name,
            self.fonts.body,
            self.fonts.badge,
            self.fonts.desc,
        ] {
            if !font.is_invalid() {
                unsafe {
                    let _ = DeleteObject(font.into());
                }
                gdi_note(-1);
            }
        }
        for brush in self.brushes.drain(..) {
            if !brush.is_invalid() {
                unsafe {
                    let _ = DeleteObject(brush.into());
                }
                gdi_note(-1);
            }
        }
        for pen in self.pens.drain(..) {
            if !pen.is_invalid() {
                unsafe {
                    let _ = DeleteObject(pen.into());
                }
                gdi_note(-1);
            }
        }
    }
}

impl Ui {
    /// Paint the whole panel into `dc` and return its rectangle (screen
    /// coordinates within the client), excluding the soft shadow.
    pub fn paint(
        &mut self,
        dc: HDC,
        layout: Layout,
        settings: Settings,
        limits: [f32; 4],
    ) -> RECT {
        let need_new = self
            .paint_cache
            .as_ref()
            .is_none_or(|c| c.dc != dc || c.scale != layout.scale);
        if need_new {
            self.paint_cache = None;
            self.paint_cache = Some(PaintCache::new(dc, layout));
        }
        if !self.nav.row.visible(settings.anchor) {
            self.nav.row = menu::visible_rows(settings.anchor)
                .first()
                .copied()
                .unwrap_or(Row::Anchor);
        }
        let moving = self.nav.moving;
        let selected = self.nav.row;
        let save_error = self.save_error;
        let cache = self.paint_cache.as_ref().expect("paint resources");
        if moving {
            cache.draw_moving(settings);
            layout.rect(0, 0, MOVING_W, MOVING_H)
        } else {
            cache.draw_panel(settings, limits, selected, save_error);
            let height = group_geometry(settings.anchor).height;
            layout.rect(0, 0, PANEL_W, height)
        }
    }
}

// Only system XInput, never a proxy DLL in the VODKA/VISE directory.
#[repr(C)]
#[derive(Default)]
struct XState {
    packet: u32,
    buttons: u16,
    triggers: [u8; 2],
    sticks: [i16; 4],
}
type XGet = unsafe extern "system" fn(u32, *mut XState) -> u32;

pub(super) struct Pad {
    get: Option<XGet>,
    slot: Option<u32>,
    next: Instant,
    epoch: Instant,
    chord: Chord,
    previous: u16,
}

impl Pad {
    pub fn new() -> Self {
        let mut system = [0u16; 260];
        let len = unsafe { GetSystemDirectoryW(Some(&mut system)) } as usize;
        let get = ["\\xinput1_4.dll", "\\xinput9_1_0.dll"]
            .into_iter()
            .find_map(|name| unsafe {
                if len == 0 || len >= system.len() {
                    return None;
                }
                let path: Vec<u16> = system[..len]
                    .iter()
                    .copied()
                    .chain(name.encode_utf16())
                    .chain([0])
                    .collect();
                let module =
                    LoadLibraryExW(PCWSTR(path.as_ptr()), None, LOAD_LIBRARY_SEARCH_SYSTEM32)
                        .ok()?;
                GetProcAddress(module, s!("XInputGetState"))
                    .map(|entry| std::mem::transmute::<_, XGet>(entry))
            });
        let epoch = Instant::now();
        Self {
            get,
            slot: None,
            next: epoch,
            epoch,
            chord: Chord::default(),
            previous: 0,
        }
    }
    pub fn poll(&mut self, now: Instant, active: bool, mut emit: impl FnMut(Input)) -> bool {
        let Some(get) = self.get else {
            return false;
        };
        if now < self.next {
            return false;
        }
        let buttons = |slot| {
            let mut state = XState::default();
            (crate::input_guard::menu_input(|| unsafe { get(slot, &mut state) }) == 0)
                .then_some(state.buttons)
        };
        let state = self
            .slot
            .and_then(|slot| buttons(slot).map(|b| (slot, b)))
            .or_else(|| (0..4).find_map(|slot| buttons(slot).map(|b| (slot, b))));
        self.slot = state.map(|(slot, _)| slot);
        self.next = now
            + Duration::from_millis(if state.is_none() {
                1000
            } else if active {
                16
            } else {
                45
            });
        let current = state.map_or(0, |(_, b)| b);
        let edge = current & !std::mem::replace(&mut self.previous, current);
        let mask = 0x0020 | 0x0200; // BACK + RIGHT_SHOULDER
        if self.chord.sample(
            current & mask == mask,
            current & mask == 0,
            now.duration_since(self.epoch).as_millis() as u64,
        ) {
            return true;
        }
        if active {
            for (bit, input) in [
                (1, Input::Up),
                (2, Input::Down),
                (4, Input::Left),
                (8, Input::Right),
                (0x1000, Input::Confirm),
                (0x2000, Input::Back),
            ] {
                if edge & bit != 0 {
                    emit(input);
                }
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::menu::ROWS;
    use windows::Win32::Graphics::Gdi::DeleteDC;

    #[test]
    fn sections_cover_every_row_once_in_navigation_order() {
        for anchor in [Anchor::Todos, Anchor::Podcast, Anchor::Policia, Anchor::Ninguno] {
            let flat: Vec<Row> = group_geometry(anchor)
                .groups
                .into_iter()
                .flat_map(|(_, _, rows)| rows.into_iter().map(|(row, _)| row))
                .collect();
            let expected = crate::menu::visible_rows(anchor);
            assert_eq!(flat, expected, "anchor {anchor:?}");
            let all_visible = flat.iter().eq(expected.iter());
            assert!(all_visible);
        }
        // Every row is present in at least one configuration, and own rows
        // exist only when their channel is unanchored.
        let all: Vec<Row> = group_geometry(Anchor::Ninguno)
            .groups
            .into_iter()
            .flat_map(|(_, _, rows)| rows.into_iter().map(|(row, _)| row))
            .collect();
        assert_eq!(all.len(), ROWS.len());
        assert_eq!(all, ROWS.to_vec());
        assert!(!Row::PodcastSize.visible(Anchor::Podcast));
        assert!(!Row::PodcastSize.visible(Anchor::Todos));
        assert!(!Row::PoliceSize.visible(Anchor::Policia));
        assert!(Row::PoliceSize.visible(Anchor::Podcast));
        assert!(Row::PodcastSize.visible(Anchor::Policia));
        assert!(Row::PodcastSize.visible(Anchor::Ninguno));
        assert!(Row::PoliceSize.visible(Anchor::Ninguno));
    }

    #[test]
    fn layout_fits_1080p_1440p_and_4k_without_overlaps_or_clipping() {
        for (size, dpi) in [
            ([1920, 1080], 96),
            ([2560, 1440], 96),
            ([2560, 1440], 144),
            ([2560, 1440], 192),
            ([3840, 2160], 96),
            ([3840, 2160], 288),
            ([1280, 720], 96),
        ] {
            for anchor in [Anchor::Todos, Anchor::Podcast, Anchor::Policia, Anchor::Ninguno] {
                let layout = Layout::new(size, dpi);
                let geometry = group_geometry(anchor);
                assert!(geometry.height <= PANEL_H, "{anchor:?}");
                let panel = layout.rect(0, 0, PANEL_W, geometry.height);
                assert!(panel.left >= 0 && panel.top >= 0, "{size:?} dpi {dpi}: {panel:?}");
                assert!(panel.right <= size[0] && panel.bottom <= size[1], "{size:?} dpi {dpi}: {panel:?}");
                // Panel keeps a visible margin on every side.
                assert!(panel.left > 0 && panel.top > 0 && panel.right < size[0] && panel.bottom < size[1]);

                let mut last_bottom = layout.rect(0, PREVIEW_Y, PREVIEW_W, PREVIEW_H).bottom;
                let preview_top = layout.rect(0, PREVIEW_Y, PREVIEW_W, PREVIEW_H).top;
                let header_bottom = layout.rect(0, 72, 1, 15).bottom;
                assert!(header_bottom < preview_top, "{size:?}: header overlaps preview");
                let footer_line = layout.rect(0, geometry.footer_line_y, 1, 1);
                for (_, header, rows) in &geometry.groups {
                    let h = layout.rect(header[0], header[1], header[2], header[3]);
                    assert!(h.left >= panel.left && h.right <= panel.right, "{size:?}: section header x");
                    assert!(h.top >= last_bottom, "{size:?}: section header overlaps previous row");
                    assert!(h.bottom <= footer_line.top);
                    last_bottom = h.bottom;
                    for (_, [x, y, w, hh]) in rows {
                        let r = layout.rect(*x, *y, *w, *hh);
                        assert!(r.left >= panel.left && r.right <= panel.right, "{size:?}: row x");
                        assert!(r.top >= last_bottom, "{size:?}: row overlap");
                        assert!(r.bottom <= footer_line.top);
                        last_bottom = r.bottom;
                    }
                }
                let line = layout.rect(0, geometry.footer_line_y, 1, 1);
                let help1 = layout.rect(0, geometry.help1_y, 1, 1);
                let help2 = layout.rect(0, geometry.help2_y, 1, 1);
                assert!(line.top >= last_bottom);
                assert!(help1.top > line.bottom);
                assert!(help2.top > help1.bottom);
                assert!(help2.bottom < panel.bottom);
                // The row description line stays inside the footer and above the hints.
                let desc = layout.rect(28, geometry.help1_y, 696 - 28, 16);
                assert!(desc.left >= panel.left && desc.right <= panel.right, "{size:?}: desc x");
                assert!(desc.top > line.bottom, "{size:?}: desc overlaps row area");
                assert!(desc.bottom <= help2.top, "{size:?}: desc overlaps hints");
                // No row drawn below the panel and the footer fits.
                assert!(panel.bottom >= help2.bottom);

                let moving = layout.rect(0, 0, MOVING_W, MOVING_H);
                assert!(moving.right <= size[0] && moving.bottom <= size[1]);
            }
        }
    }

    #[test]
    fn menu_texts_are_aligned_and_cover_every_label() {
        let es: Vec<&str> = include_str!("../datos/menu.es.txt").lines().collect();
        let en: Vec<&str> = include_str!("../datos/menu.en.txt").lines().collect();
        assert_eq!(es.len(), en.len(), "ES/EN menu texts must have the same line count");
        assert!(es.len() >= 78, "menu texts are missing labels or descriptions: {}", es.len());
        for (i, (a, b)) in es.iter().zip(&en).enumerate() {
            assert!(!a.trim().is_empty(), "empty ES label/description {i}");
            assert!(!b.trim().is_empty(), "empty EN label/description {i}");
        }
        for row in ROWS {
            assert!(!label(false, row_label(row)).is_empty(), "missing ES row {row:?}");
            assert!(!label(true, row_label(row)).is_empty(), "missing EN row {row:?}");
            assert!(!label(false, row_desc(row)).is_empty(), "missing ES description {row:?}");
            assert!(!label(true, row_desc(row)).is_empty(), "missing EN description {row:?}");
        }
    }

    #[test]
    fn every_row_has_a_short_description_in_both_languages() {
        for row in ROWS {
            for english in [false, true] {
                let text = label(english, row_desc(row));
                let lang = if english { "EN" } else { "ES" };
                assert!(!text.trim().is_empty(), "missing {lang} description for {row:?}");
                assert!(
                    text.chars().count() <= 70,
                    "{lang} description for {row:?} is {} chars: {text}",
                    text.chars().count()
                );
                assert!(text.ends_with('.'), "{lang} description is not a sentence: {text}");
            }
            assert_ne!(
                label(false, row_desc(row)),
                label(true, row_desc(row)),
                "ES and EN descriptions should differ for {row:?}"
            );
        }
    }

    #[test]
    fn descriptions_fit_the_footer_at_1080p_1440p_and_4k() {
        let dc = unsafe { CreateCompatibleDC(None) };
        assert!(!dc.is_invalid());
        for (size, dpi) in [
            ([1920, 1080], 96),
            ([2560, 1440], 144),
            ([2560, 1440], 192),
            ([3840, 2160], 96),
            ([3840, 2160], 288),
        ] {
            let layout = Layout::new(size, dpi);
            let cache = PaintCache::new(dc, layout);
            let limit = layout.px(696 - 28);
            for row in ROWS {
                for english in [false, true] {
                    let text = label(english, row_desc(row));
                    let (width, _) = cache.measure_px(text, cache.fonts.desc);
                    assert!(
                        width <= limit,
                        "{size:?} dpi {dpi}: {text:?} is {width}px > {limit}px"
                    );
                }
            }
            drop(cache);
        }
        assert_eq!(gdi_live(), 0, "fonts/brushes/pens must be released");
        unsafe {
            let _ = DeleteDC(dc);
        }
    }

    #[test]
    fn measured_text_fits_every_box_and_never_overlaps_anywhere() {
        let dc = unsafe { CreateCompatibleDC(None) };
        assert!(!dc.is_invalid());
        let sizes = [
            [1280, 720],
            [1920, 1080],
            [2560, 1440],
            [3840, 2160],
        ];
        let dpis = [96, 144, 192];
        let extremes = menu::ChannelStyle {
            size: Some(10.0),
            opacity: Some(255),
            outline: Some(1.0),
            shadow: Some(1.0),
            position: None,
            position_set: false,
        };
        for size in sizes {
            for dpi in dpis {
                let layout = Layout::new(size, dpi);
                let cache = PaintCache::new(dc, layout);
                for anchor in [
                    Anchor::Todos,
                    Anchor::Podcast,
                    Anchor::Policia,
                    Anchor::Ninguno,
                ] {
                    for english in [false, true] {
                        let settings = Settings {
                            anchor,
                            menu_language: if english {
                                MenuLanguage::English
                            } else {
                                MenuLanguage::Spanish
                            },
                            minimum: 3000,
                            podcast: extremes,
                            police_style: extremes,
                            ..Default::default()
                        };
                        let geometry = group_geometry(anchor);
                        let panel = layout.rect(0, 0, PANEL_W, geometry.height);
                        let limits = [10.0, 255.0, 1.0, 1.0];
                        for row in menu::visible_rows(anchor) {
                            cache.clear_record();
                            cache.draw_panel(settings, limits, row, false);
                            let drawn = cache.take_record();
                            assert!(!drawn.is_empty(), "no text drawn for {row:?}");
                            for text in &drawn {
                                let b = text.bbox();
                                let c = text.container;
                                assert!(
                                    b[0] >= c[0] && b[1] >= c[1] && b[2] <= c[2] && b[3] <= c[3],
                                    "{size:?} dpi {dpi} {anchor:?} english={english} row {row:?}: \
                                     {:?} bbox {b:?} exceeds container {c:?}",
                                    text.text
                                );
                                assert!(
                                    b[0] >= panel.left
                                        && b[1] >= panel.top
                                        && b[2] <= panel.right
                                        && b[3] <= panel.bottom,
                                    "{size:?} dpi {dpi} {anchor:?} english={english} row {row:?}: \
                                     {:?} bbox {b:?} exceeds panel {panel:?}",
                                    text.text
                                );
                            }
                            for i in 0..drawn.len() {
                                for j in i + 1..drawn.len() {
                                    let (a, b) = (drawn[i].bbox(), drawn[j].bbox());
                                    let overlap =
                                        a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3];
                                    assert!(
                                        !overlap,
                                        "{size:?} dpi {dpi} {anchor:?} english={english} row {row:?}: \
                                         {:?} {a:?} overlaps {:?} {b:?}",
                                        drawn[i].text, drawn[j].text
                                    );
                                }
                            }
                            if row == Row::Anchor {
                                let plan = cache
                                    .segment_plan_for(row, english, settings, 0)
                                    .expect("anchor segments");
                                assert!(
                                    !plan.cycle && plan.items.len() == 4,
                                    "{size:?} dpi {dpi} english={english}: anchor must keep \
                                     its four labels, got {plan:?}"
                                );
                                for (item, line) in plan.items.iter().zip([62, 63, 64, 65]) {
                                    assert_eq!(item.text, label(english, line));
                                }
                                assert!(plan.outer[0] >= ROW_X + 18 + LABEL_GAP);
                                assert_eq!(plan.outer[0] + plan.outer[2], SEG_RIGHT);
                            }
                        }
                        // The floating "move subtitle" card uses the same fonts.
                        cache.clear_record();
                        cache.draw_moving(settings);
                        let drawn = cache.take_record();
                        let moving = layout.rect(0, 0, MOVING_W, MOVING_H);
                        for text in &drawn {
                            let b = text.bbox();
                            assert!(
                                b[2] <= moving.right && b[3] <= moving.bottom,
                                "{size:?} dpi {dpi}: moving text {:?} {b:?} exceeds {moving:?}",
                                text.text
                            );
                        }
                    }
                }
                drop(cache);
            }
        }
        assert_eq!(gdi_live(), 0, "all GDI objects must be released");
        unsafe {
            let _ = DeleteDC(dc);
        }
    }

    fn luminance([r, g, b]: [u8; 3]) -> f32 {
        let channel = |c: u8| {
            let c = f32::from(c) / 255.0;
            if c <= 0.03928 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * channel(r) + 0.7152 * channel(g) + 0.0722 * channel(b)
    }

    fn contrast(a: [u8; 3], b: [u8; 3]) -> f32 {
        let (la, lb) = (luminance(a), luminance(b));
        (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
    }

    #[test]
    fn preview_speaker_follows_the_menu_language() {
        assert_eq!(preview_speaker(false), "Locutor");
        assert_eq!(preview_speaker(true), "Speaker");
    }

    #[test]
    fn palette_text_pairs_meet_wcag_aa_contrast() {
        let base = PALETTE[C_PANEL];
        for (name, color) in [
            ("ink", PALETTE[C_INK]),
            ("muted", PALETTE[C_MUTED]),
            ("faint", PALETTE[C_FAINT]),
            ("section", PALETTE[C_SECTION]),
            ("accent", PALETTE[C_ACCENT]),
            ("warn", PALETTE[C_WARN]),
            ("gold", PALETTE[C_GOLD]),
        ] {
            let ratio = contrast(color, base);
            assert!(ratio >= 4.5, "{name} on panel base: {ratio:.2} < 4.5");
        }
        for (name, pill) in [
            ("first", PALETTE[C_PILL_BANDS]),
            ("mid", PALETTE[C_ROW_SEL]),
            ("last", PALETTE[C_PILL_BANDS + GRADIENT_BANDS - 1]),
        ] {
            let ratio = contrast(PALETTE[C_INK], pill);
            assert!(ratio >= 4.5, "ink on selected pill {name}: {ratio:.2} < 4.5");
        }
        assert!(contrast(PALETTE[C_DARK_TEXT], PALETTE[C_ACCENT]) >= 4.5);
        assert!(contrast(PALETTE[C_INK], PALETTE[C_ACCENT_DIM]) >= 4.5);
        assert!(contrast(PALETTE[C_INK], PALETTE[C_PREVIEW_BG]) >= 4.5);
        assert!(contrast(PALETTE[C_GOLD], PALETTE[C_PREVIEW_BG]) >= 4.5);
    }

    #[test]
    fn paint_resources_are_created_once_and_released() {
        let dc = unsafe { CreateCompatibleDC(None) };
        assert!(!dc.is_invalid());
        let layout = Layout::new([1920, 1080], 96);
        let base = gdi_live();
        {
            let cache = PaintCache::new(dc, layout);
            assert!(gdi_live() > base, "PaintCache should create GDI objects");
            let first = gdi_live();
            // Drawing with the same cache does not create more GDI objects.
            cache.draw_panel(Settings::default(), [2.8, 0.0, 0.13, 0.1], Row::Anchor, false);
            assert_eq!(gdi_live(), first);
        }
        assert_eq!(gdi_live(), base, "all GDI objects must be released");
        unsafe {
            let _ = DeleteDC(dc);
        }
    }
}
