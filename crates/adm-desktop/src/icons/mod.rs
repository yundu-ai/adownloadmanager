pub mod actions;
pub use actions::*;

use dioxus::prelude::*;

#[derive(Props, Clone, PartialEq)]
pub struct IconProps {
    #[props(default = 16)]
    pub size: u32,
}

#[component]
pub fn IconSidebar(props: IconProps) -> Element {
    rsx! {
        svg { width: "{props.size}", height: "{props.size}", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "1.75", stroke_linecap: "round", stroke_linejoin: "round",
            rect { x: "3", y: "4", width: "18", height: "16", rx: "2" }
            line { x1: "9", y1: "4", x2: "9", y2: "20" }
        }
    }
}

#[component]
pub fn IconPlus(props: IconProps) -> Element {
    rsx! {
        svg { width: "{props.size}", height: "{props.size}", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "2", stroke_linecap: "round", stroke_linejoin: "round",
            line { x1: "12", y1: "5", x2: "12", y2: "19" }
            line { x1: "5", y1: "12", x2: "19", y2: "12" }
        }
    }
}

#[component]
pub fn IconFilm(props: IconProps) -> Element {
    rsx! {
        svg { width: "{props.size}", height: "{props.size}", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "1.75", stroke_linecap: "round", stroke_linejoin: "round",
            rect { x: "3", y: "5", width: "18", height: "14", rx: "2" }
            polygon { points: "10 9 15 12 10 15 10 9" }
        }
    }
}

#[component]
pub fn IconStack(props: IconProps) -> Element {
    rsx! {
        svg { width: "{props.size}", height: "{props.size}", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "1.75", stroke_linecap: "round", stroke_linejoin: "round",
            polygon { points: "12 3 3 8 12 13 21 8 12 3" }
            polyline { points: "3 13 12 18 21 13" }
            polyline { points: "3 17.5 12 22 21 17.5" }
        }
    }
}

#[component]
pub fn IconGlobe(props: IconProps) -> Element {
    rsx! {
        svg { width: "{props.size}", height: "{props.size}", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "1.75", stroke_linecap: "round", stroke_linejoin: "round",
            circle { cx: "12", cy: "12", r: "9" }
            ellipse { cx: "12", cy: "12", rx: "4", ry: "9" }
            line { x1: "3.6", y1: "9", x2: "20.4", y2: "9" }
            line { x1: "3.6", y1: "15", x2: "20.4", y2: "15" }
        }
    }
}

#[component]
pub fn IconSearch(props: IconProps) -> Element {
    rsx! {
        svg { width: "{props.size}", height: "{props.size}", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "1.8", stroke_linecap: "round", stroke_linejoin: "round",
            circle { cx: "11", cy: "11", r: "7" }
            line { x1: "16.5", y1: "16.5", x2: "21", y2: "21" }
        }
    }
}

#[component]
pub fn IconX(props: IconProps) -> Element {
    rsx! {
        svg { width: "{props.size}", height: "{props.size}", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "2", stroke_linecap: "round", stroke_linejoin: "round",
            line { x1: "18", y1: "6", x2: "6", y2: "18" }
            line { x1: "6", y1: "6", x2: "18", y2: "18" }
        }
    }
}

#[component]
pub fn IconGauge(props: IconProps) -> Element {
    rsx! {
        svg { width: "{props.size}", height: "{props.size}", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "1.75", stroke_linecap: "round", stroke_linejoin: "round",
            path { d: "M4 16a8 8 0 1 1 16 0" }
            line { x1: "12", y1: "16", x2: "16", y2: "11" }
            circle { cx: "12", cy: "16", r: "1.5" }
        }
    }
}

#[component]
pub fn IconSun(props: IconProps) -> Element {
    rsx! {
        svg { width: "{props.size}", height: "{props.size}", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "1.75", stroke_linecap: "round", stroke_linejoin: "round",
            circle { cx: "12", cy: "12", r: "4" }
            line { x1: "12", y1: "2.5", x2: "12", y2: "5" }
            line { x1: "12", y1: "19", x2: "12", y2: "21.5" }
            line { x1: "4.9", y1: "4.9", x2: "6.7", y2: "6.7" }
            line { x1: "17.3", y1: "17.3", x2: "19.1", y2: "19.1" }
            line { x1: "2.5", y1: "12", x2: "5", y2: "12" }
            line { x1: "19", y1: "12", x2: "21.5", y2: "12" }
            line { x1: "4.9", y1: "19.1", x2: "6.7", y2: "17.3" }
            line { x1: "17.3", y1: "6.7", x2: "19.1", y2: "4.9" }
        }
    }
}

#[component]
pub fn IconMoon(props: IconProps) -> Element {
    rsx! {
        svg { width: "{props.size}", height: "{props.size}", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "1.75", stroke_linecap: "round", stroke_linejoin: "round",
            path { d: "M20 14.5A8 8 0 1 1 9.5 4a6.5 6.5 0 0 0 10.5 10.5Z" }
        }
    }
}

#[component]
pub fn IconMonitor(props: IconProps) -> Element {
    rsx! {
        svg { width: "{props.size}", height: "{props.size}", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "1.75", stroke_linecap: "round", stroke_linejoin: "round",
            rect { x: "3", y: "4", width: "18", height: "12", rx: "2" }
            line { x1: "8", y1: "20", x2: "16", y2: "20" }
            line { x1: "12", y1: "16", x2: "12", y2: "20" }
        }
    }
}

#[component]
pub fn IconInbox(props: IconProps) -> Element {
    rsx! {
        svg { width: "{props.size}", height: "{props.size}", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "1.75", stroke_linecap: "round", stroke_linejoin: "round",
            polyline { points: "3 13 7 5 17 5 21 13" }
            path { d: "M3 13h5l2 3h4l2-3h5v6a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1v-6Z" }
        }
    }
}

#[component]
pub fn IconArrowDown(props: IconProps) -> Element {
    rsx! {
        svg { width: "{props.size}", height: "{props.size}", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "1.9", stroke_linecap: "round", stroke_linejoin: "round",
            line { x1: "12", y1: "4", x2: "12", y2: "16" }
            polyline { points: "7 11 12 16 17 11" }
            line { x1: "5", y1: "20", x2: "19", y2: "20" }
        }
    }
}

#[component]
pub fn IconClock(props: IconProps) -> Element {
    rsx! {
        svg { width: "{props.size}", height: "{props.size}", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "1.75", stroke_linecap: "round", stroke_linejoin: "round",
            circle { cx: "12", cy: "12", r: "9" }
            polyline { points: "12 7 12 12 15.5 14" }
        }
    }
}

#[component]
pub fn IconCheckCircle(props: IconProps) -> Element {
    rsx! {
        svg { width: "{props.size}", height: "{props.size}", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "1.75", stroke_linecap: "round", stroke_linejoin: "round",
            circle { cx: "12", cy: "12", r: "9" }
            polyline { points: "8.5 12.2 10.8 14.5 15.8 9.5" }
        }
    }
}

#[component]
pub fn IconPauseCircle(props: IconProps) -> Element {
    rsx! {
        svg { width: "{props.size}", height: "{props.size}", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "1.75", stroke_linecap: "round", stroke_linejoin: "round",
            circle { cx: "12", cy: "12", r: "9" }
            line { x1: "10", y1: "9", x2: "10", y2: "15" }
            line { x1: "14", y1: "9", x2: "14", y2: "15" }
        }
    }
}

#[component]
pub fn IconFolder(props: IconProps) -> Element {
    rsx! {
        svg { width: "{props.size}", height: "{props.size}", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "1.75", stroke_linecap: "round", stroke_linejoin: "round",
            path { d: "M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V7Z" }
        }
    }
}

#[component]
pub fn IconQueueDownload(props: IconProps) -> Element {
    rsx! {
        svg { width: "{props.size}", height: "{props.size}", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "1.75", stroke_linecap: "round", stroke_linejoin: "round",
            line { x1: "4", y1: "6", x2: "14", y2: "6" }
            line { x1: "4", y1: "11", x2: "12", y2: "11" }
            line { x1: "4", y1: "16", x2: "10", y2: "16" }
            line { x1: "17", y1: "9", x2: "17", y2: "18" }
            polyline { points: "14 15 17 18 20 15" }
        }
    }
}

#[component]
pub fn IconQueueSync(props: IconProps) -> Element {
    rsx! {
        svg { width: "{props.size}", height: "{props.size}", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "1.75", stroke_linecap: "round", stroke_linejoin: "round",
            path { d: "M20 11a8 8 0 0 0-14.5-4.5L4 8" }
            polyline { points: "4 4 4 8 8 8" }
            path { d: "M4 13a8 8 0 0 0 14.5 4.5L20 16" }
            polyline { points: "20 20 20 16 16 16" }
        }
    }
}

#[component]
pub fn IconPlay(props: IconProps) -> Element {
    rsx! {
        svg { width: "{props.size}", height: "{props.size}", view_box: "0 0 24 24", fill: "currentColor", stroke: "none",
            polygon { points: "7 5 19 12 7 19 7 5" }
        }
    }
}

#[component]
pub fn IconStop(props: IconProps) -> Element {
    rsx! {
        svg { width: "{props.size}", height: "{props.size}", view_box: "0 0 24 24", fill: "currentColor", stroke: "none",
            rect { x: "6", y: "6", width: "12", height: "12", rx: "2" }
        }
    }
}

#[component]
pub fn IconSliders(props: IconProps) -> Element {
    rsx! {
        svg { width: "{props.size}", height: "{props.size}", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "1.75", stroke_linecap: "round", stroke_linejoin: "round",
            line { x1: "4", y1: "7", x2: "20", y2: "7" }
            line { x1: "4", y1: "17", x2: "20", y2: "17" }
            circle { cx: "9", cy: "7", r: "2.5", fill: "var(--background)" }
            circle { cx: "15", cy: "17", r: "2.5", fill: "var(--background)" }
        }
    }
}

#[component]
pub fn IconCalendar(props: IconProps) -> Element {
    rsx! {
        svg { width: "{props.size}", height: "{props.size}", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "1.75", stroke_linecap: "round", stroke_linejoin: "round",
            rect { x: "3", y: "5", width: "18", height: "16", rx: "2" }
            line { x1: "8", y1: "3", x2: "8", y2: "7" }
            line { x1: "16", y1: "3", x2: "16", y2: "7" }
            line { x1: "3", y1: "10", x2: "21", y2: "10" }
        }
    }
}

#[component]
pub fn IconSortIndicator(asc: bool) -> Element {
    rsx! {
        svg { width: "12", height: "12", view_box: "0 0 16 16", fill: "none", stroke: "currentColor", stroke_width: "1.8", stroke_linecap: "round", stroke_linejoin: "round",
            if asc {
                polyline { points: "4 10 8 6 12 10" }
            } else {
                polyline { points: "4 6 8 10 12 6" }
            }
        }
    }
}
