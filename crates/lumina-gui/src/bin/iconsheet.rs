//! A sheet of every mark of the interface, so a broken one is easy to see.

use gpui::div;
use gpui::prelude::*;
use gpui::px;
use gpui::size;
use gpui::{AppContext, Context, HeadlessAppContext, Render, Window};
use lumina_gui::ui::icons::Icon;
use lumina_gui::ui::kit::icon;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

/// The sheet itself.
struct Sheet;

impl Render for Sheet {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let mut grid = div()
            .flex()
            .flex_wrap()
            .p_4()
            .gap_4()
            .size_full()
            .bg(gpui::rgb(0x203040));
        let body = String::from("<path d=\"m9 18 6-6-6-6\"/>");
        let variants = [
            ("rgb-float", format!("<svg xmlns='http://www.w3.org/2000/svg' width='48' height='48' viewBox='0 0 24 24' fill='none' stroke='rgb(0.9372549,0.9294118,0.9098039)' stroke-width='2' stroke-linecap='round' stroke-linejoin='round'>{body}</svg>")),
            ("rgb-int", format!("<svg xmlns='http://www.w3.org/2000/svg' width='48' height='48' viewBox='0 0 24 24' fill='none' stroke='rgb(239,237,232)' stroke-width='2' stroke-linecap='round' stroke-linejoin='round'>{body}</svg>")),
            ("hex", format!("<svg xmlns='http://www.w3.org/2000/svg' width='48' height='48' viewBox='0 0 24 24' fill='none' stroke='#efede8' stroke-width='2' stroke-linecap='round' stroke-linejoin='round'>{body}</svg>")),
            ("named", format!("<svg xmlns='http://www.w3.org/2000/svg' width='48' height='48' viewBox='0 0 24 24' fill='none' stroke='white' stroke-width='2' stroke-linecap='round' stroke-linejoin='round'>{body}</svg>")),
            ("none", format!("<svg xmlns='http://www.w3.org/2000/svg' width='48' height='48' viewBox='0 0 24 24'>{body}</svg>")),
        ];
        for (label, data) in variants {
            grid = grid.child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_1()
                    .child(
                        gpui::svg()
                            .data(data.as_bytes())
                            .size(px(48.0))
                            .text_color(gpui::rgb(0xefede8)),
                    )
                    .child(div().text_size(px(9.0)).child(label)),
            );
        }
        for name in ALL {
            grid = grid.child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_1()
                    .child(icon(*name, 24.0, gpui::rgb(0xefede8)))
                    .child(div().text_size(px(9.0)).child(name.name())),
            );
        }
        grid
    }
}

/// Every mark, in the order they are drawn.
const ALL: &[Icon] = &[
    Icon::Activity,
    Icon::AlertCircle,
    Icon::ArrowDown,
    Icon::ArrowRight,
    Icon::ArrowUp,
    Icon::ArrowUpDown,
    Icon::Ban,
    Icon::ChartNoAxesCombined,
    Icon::Check,
    Icon::ChevronDown,
    Icon::ChevronLeft,
    Icon::ChevronRight,
    Icon::ChevronUp,
    Icon::ChevronsUpDown,
    Icon::Circle,
    Icon::CircleDot,
    Icon::Clock3,
    Icon::Copy,
    Icon::Cpu,
    Icon::Download,
    Icon::Eye,
    Icon::EyeOff,
    Icon::FileText,
    Icon::Filter,
    Icon::FolderSync,
    Icon::Gauge,
    Icon::Globe,
    Icon::HardDrive,
    Icon::Info,
    Icon::Key,
    Icon::Link2,
    Icon::List,
    Icon::Loader2,
    Icon::Lock,
    Icon::MemoryStick,
    Icon::Menu,
    Icon::Monitor,
    Icon::MoreHorizontal,
    Icon::Network,
    Icon::Pause,
    Icon::Pencil,
    Icon::Play,
    Icon::Plug,
    Icon::Plus,
    Icon::Power,
    Icon::QrCode,
    Icon::Radio,
    Icon::RefreshCw,
    Icon::RotateCw,
    Icon::Route,
    Icon::ScrollText,
    Icon::Search,
    Icon::Server,
    Icon::ServerCrash,
    Icon::Settings,
    Icon::Settings2,
    Icon::Share2,
    Icon::ShieldAlert,
    Icon::ShieldCheck,
    Icon::Signal,
    Icon::SlidersHorizontal,
    Icon::Square,
    Icon::Star,
    Icon::Terminal,
    Icon::Timer,
    Icon::Trash,
    Icon::Trash2,
    Icon::Upload,
    Icon::Users,
    Icon::Waypoints,
    Icon::Wifi,
    Icon::Workflow,
    Icon::X,
    Icon::Zap,
];

fn main() -> anyhow::Result<()> {
    let folder = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "/tmp/lumina-shots".to_string());
    std::fs::create_dir_all(&folder)?;

    let text_system = Arc::new(gpui_renderer_wgpu::CosmicTextSystem::new("Inter"));
    let mut cx = HeadlessAppContext::with_platform(text_system, Arc::new(()), || {
        gpui_platform::current_headless_renderer()
    });
    cx.allow_parking();

    let cell: Rc<RefCell<Option<gpui::Entity<Sheet>>>> = Rc::new(RefCell::new(None));
    let holder = cell.clone();

    let window = cx.open_window(size(px(900.), px(600.)), move |_window, cx| {
        let sheet = cx.new(|_| Sheet);
        *holder.borrow_mut() = Some(sheet.clone());
        sheet
    })?;

    let sheet = cell.borrow().clone().expect("the sheet did not open");
    sheet.update(&mut cx, |_, cx| cx.notify());
    cx.update_window(window.clone().into(), |_, window, _| window.refresh())
        .ok();
    cx.run_until_parked();

    let image = cx.capture_screenshot(window.clone().into())?;
    let path = format!("{}/icons.png", folder);
    image.save(&path)?;
    println!("wrote {}", path);
    Ok(())
}
