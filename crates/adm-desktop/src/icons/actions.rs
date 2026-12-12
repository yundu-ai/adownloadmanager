use dioxus::prelude::*;

use super::IconProps;

#[component]
pub fn IconPause(props: IconProps) -> Element {
    rsx! {
        svg { width: "{props.size}", height: "{props.size}", view_box: "0 0 24 24", fill: "currentColor", stroke: "none",
            rect { x: "6", y: "5", width: "4", height: "14", rx: "1" }
            rect { x: "14", y: "5", width: "4", height: "14", rx: "1" }
        }
    }
}

#[component]
pub fn IconTrash(props: IconProps) -> Element {
    rsx! {
        svg { width: "{props.size}", height: "{props.size}", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "1.75", stroke_linecap: "round", stroke_linejoin: "round",
            polyline { points: "3 6 5 6 21 6" }
            path { d: "M19 6l-1 14a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2L5 6" }
            path { d: "M10 11v6" }
            path { d: "M14 11v6" }
            path { d: "M9 6V4a1 1 0 0 1 1-1h4a1 1 0 0 1 1 1v2" }
        }
    }
}

#[component]
pub fn IconCopy(props: IconProps) -> Element {
    rsx! {
        svg { width: "{props.size}", height: "{props.size}", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "1.75", stroke_linecap: "round", stroke_linejoin: "round",
            rect { x: "9", y: "9", width: "13", height: "13", rx: "2" }
            path { d: "M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1" }
        }
    }
}

#[component]
pub fn IconRefresh(props: IconProps) -> Element {
    rsx! {
        svg { width: "{props.size}", height: "{props.size}", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "1.75", stroke_linecap: "round", stroke_linejoin: "round",
            path { d: "M21 12a9 9 0 1 1-2.6-6.4L21 8" }
            polyline { points: "21 3 21 8 16 8" }
        }
    }
}

#[component]
pub fn IconColumns(props: IconProps) -> Element {
    rsx! {
        svg { width: "{props.size}", height: "{props.size}", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "1.75", stroke_linecap: "round", stroke_linejoin: "round",
            rect { x: "3", y: "4", width: "18", height: "16", rx: "2" }
            line { x1: "9", y1: "4", x2: "9", y2: "20" }
            line { x1: "15", y1: "4", x2: "15", y2: "20" }
        }
    }
}

#[component]
pub fn IconArchive(props: IconProps) -> Element {
    rsx! {
        svg { width: "{props.size}", height: "{props.size}", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "1.75", stroke_linecap: "round", stroke_linejoin: "round",
            rect { x: "3", y: "4", width: "18", height: "5", rx: "1" }
            path { d: "M5 9v10a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V9" }
            line { x1: "10", y1: "13", x2: "14", y2: "13" }
        }
    }
}

#[component]
pub fn IconShield(props: IconProps) -> Element {
    rsx! {
        svg { width: "{props.size}", height: "{props.size}", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "1.75", stroke_linecap: "round", stroke_linejoin: "round",
            path { d: "M12 3l7 3v6c0 4.5-3 7.8-7 9-4-1.2-7-4.5-7-9V6l7-3Z" }
            polyline { points: "9 12.2 11.2 14.4 15.5 10" }
        }
    }
}

#[component]
pub fn IconChevronUp(props: IconProps) -> Element {
    rsx! {
        svg { width: "{props.size}", height: "{props.size}", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "2", stroke_linecap: "round", stroke_linejoin: "round",
            polyline { points: "18 15 12 9 6 15" }
        }
    }
}

#[component]
pub fn IconChevronDown(props: IconProps) -> Element {
    rsx! {
        svg { width: "{props.size}", height: "{props.size}", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "2", stroke_linecap: "round", stroke_linejoin: "round",
            polyline { points: "6 9 12 15 18 9" }
        }
    }
}

#[component]
pub fn IconExternalLink(props: IconProps) -> Element {
    rsx! {
        svg { width: "{props.size}", height: "{props.size}", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "1.75", stroke_linecap: "round", stroke_linejoin: "round",
            path { d: "M15 3h6v6" }
            line { x1: "10", y1: "14", x2: "21", y2: "3" }
            path { d: "M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6" }
        }
    }
}

#[component]
pub fn IconClipboard(props: IconProps) -> Element {
    rsx! {
        svg { width: "{props.size}", height: "{props.size}", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "1.75", stroke_linecap: "round", stroke_linejoin: "round",
            rect { x: "8", y: "2", width: "8", height: "4", rx: "1" }
            path { d: "M16 4h2a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2h2" }
        }
    }
}

#[component]
pub fn IconAlertTriangle(props: IconProps) -> Element {
    rsx! {
        svg { width: "{props.size}", height: "{props.size}", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "1.8", stroke_linecap: "round", stroke_linejoin: "round",
            path { d: "M10.3 3.9L1.8 18a2 2 0 0 0 1.7 3h17a2 2 0 0 0 1.7-3L13.7 3.9a2 2 0 0 0-3.4 0Z" }
            line { x1: "12", y1: "9", x2: "12", y2: "13" }
            line { x1: "12", y1: "17", x2: "12.01", y2: "17" }
        }
    }
}

#[component]
pub fn IconFolderOpen(props: IconProps) -> Element {
    rsx! {
        svg { width: "{props.size}", height: "{props.size}", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "1.75", stroke_linecap: "round", stroke_linejoin: "round",
            path { d: "M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v1H3V7Z" }
            path { d: "M3 10h18l-1.5 8a2 2 0 0 1-2 1.6H6.5a2 2 0 0 1-2-1.6L3 10Z" }
        }
    }
}

#[component]
pub fn IconEdit(props: IconProps) -> Element {
    rsx! {
        svg { width: "{props.size}", height: "{props.size}", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "1.75", stroke_linecap: "round", stroke_linejoin: "round",
            path { d: "M12 20h9" }
            path { d: "M16.5 3.5a2.1 2.1 0 0 1 3 3L7 19l-4 1 1-4L16.5 3.5Z" }
        }
    }
}

#[component]
pub fn IconRotateCcw(props: IconProps) -> Element {
    rsx! {
        svg { width: "{props.size}", height: "{props.size}", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "1.75", stroke_linecap: "round", stroke_linejoin: "round",
            polyline { points: "1 4 1 10 7 10" }
            path { d: "M3.5 15a9 9 0 1 0 2.1-9.4L1 10" }
        }
    }
}

#[component]
pub fn IconRadio(props: IconProps) -> Element {
    rsx! {
        svg { width: "{props.size}", height: "{props.size}", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "1.8", stroke_linecap: "round", stroke_linejoin: "round",
            circle { cx: "12", cy: "12", r: "2.5", fill: "currentColor" }
            path { d: "M8.5 8.5a5 5 0 0 0 0 7" }
            path { d: "M15.5 8.5a5 5 0 0 1 0 7" }
            path { d: "M5.5 5.5a9.2 9.2 0 0 0 0 13" }
            path { d: "M18.5 5.5a9.2 9.2 0 0 1 0 13" }
        }
    }
}

#[component]
pub fn IconBroom(props: IconProps) -> Element {
    rsx! {
        svg { width: "{props.size}", height: "{props.size}", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "1.75", stroke_linecap: "round", stroke_linejoin: "round",
            path { d: "M19 5l-7 7" }
            path { d: "M5 19l4-8 6 6-8 4-2-2Z" }
        }
    }
}

#[component]
pub fn IconPin(props: IconProps) -> Element {
    rsx! {
        svg { width: "{props.size}", height: "{props.size}", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "1.75", stroke_linecap: "round", stroke_linejoin: "round",
            path { d: "M12 17v5" }
            path { d: "M9 3h6l-1 6 3 3v2H7v-2l3-3-1-6Z" }
        }
    }
}

#[component]
pub fn IconTarget(props: IconProps) -> Element {
    rsx! {
        svg { width: "{props.size}", height: "{props.size}", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "1.75", stroke_linecap: "round", stroke_linejoin: "round",
            circle { cx: "12", cy: "12", r: "9" }
            circle { cx: "12", cy: "12", r: "4.5" }
            circle { cx: "12", cy: "12", r: "1.5", fill: "currentColor" }
        }
    }
}

#[component]
pub fn IconGrip(props: IconProps) -> Element {
    rsx! {
        svg { width: "{props.size}", height: "{props.size}", view_box: "0 0 24 24", fill: "currentColor", stroke: "none",
            circle { cx: "9", cy: "6", r: "1.5" }
            circle { cx: "15", cy: "6", r: "1.5" }
            circle { cx: "9", cy: "12", r: "1.5" }
            circle { cx: "15", cy: "12", r: "1.5" }
            circle { cx: "9", cy: "18", r: "1.5" }
            circle { cx: "15", cy: "18", r: "1.5" }
        }
    }
}

#[component]
pub fn IconPower(props: IconProps) -> Element {
    rsx! {
        svg { width: "{props.size}", height: "{props.size}", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "2", stroke_linecap: "round", stroke_linejoin: "round",
            path { d: "M12 3v9" }
            path { d: "M18.36 6.64a9 9 0 1 1-12.73 0" }
        }
    }
}

#[component]
pub fn IconChevronRight(props: IconProps) -> Element {
    rsx! {
        svg { width: "{props.size}", height: "{props.size}", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "2", stroke_linecap: "round", stroke_linejoin: "round",
            polyline { points: "9 18 15 12 9 6" }
        }
    }
}

#[component]
pub fn IconList(props: IconProps) -> Element {
    rsx! {
        svg { width: "{props.size}", height: "{props.size}", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "1.8", stroke_linecap: "round", stroke_linejoin: "round",
            line { x1: "8", y1: "6", x2: "21", y2: "6" }
            line { x1: "8", y1: "12", x2: "21", y2: "12" }
            line { x1: "8", y1: "18", x2: "21", y2: "18" }
            circle { cx: "4", cy: "6", r: "1" }
            circle { cx: "4", cy: "12", r: "1" }
            circle { cx: "4", cy: "18", r: "1" }
        }
    }
}

#[component]
pub fn IconGrid(props: IconProps) -> Element {
    rsx! {
        svg { width: "{props.size}", height: "{props.size}", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "1.75", stroke_linecap: "round", stroke_linejoin: "round",
            rect { x: "3", y: "3", width: "7", height: "7", rx: "1" }
            rect { x: "14", y: "3", width: "7", height: "7", rx: "1" }
            rect { x: "3", y: "14", width: "7", height: "7", rx: "1" }
            rect { x: "14", y: "14", width: "7", height: "7", rx: "1" }
        }
    }
}

#[component]
pub fn IconTree(props: IconProps) -> Element {
    rsx! {
        svg { width: "{props.size}", height: "{props.size}", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "1.75", stroke_linecap: "round", stroke_linejoin: "round",
            path { d: "M4 6h6" }
            path { d: "M7 6v12h5" }
            path { d: "M7 12h5" }
            rect { x: "12", y: "10", width: "8", height: "4", rx: "1" }
            rect { x: "12", y: "16", width: "8", height: "4", rx: "1" }
            rect { x: "10", y: "4", width: "8", height: "4", rx: "1" }
        }
    }
}

#[component]
pub fn IconImage(props: IconProps) -> Element {
    rsx! {
        svg { width: "{props.size}", height: "{props.size}", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "1.75", stroke_linecap: "round", stroke_linejoin: "round",
            rect { x: "3", y: "4", width: "18", height: "16", rx: "2" }
            circle { cx: "8.5", cy: "9.5", r: "1.5" }
            polyline { points: "21 15 16 10 5 20" }
        }
    }
}

#[component]
pub fn IconLock(props: IconProps) -> Element {
    rsx! {
        svg { width: "{props.size}", height: "{props.size}", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "1.75", stroke_linecap: "round", stroke_linejoin: "round",
            rect { x: "5", y: "11", width: "14", height: "10", rx: "2" }
            path { d: "M8 11V7a4 4 0 0 1 8 0v4" }
        }
    }
}

#[component]
pub fn IconSave(props: IconProps) -> Element {
    rsx! {
        svg { width: "{props.size}", height: "{props.size}", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "1.75", stroke_linecap: "round", stroke_linejoin: "round",
            path { d: "M19 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h11l5 5v11a2 2 0 0 1-2 2Z" }
            polyline { points: "17 21 17 13 7 13 7 21" }
            polyline { points: "7 3 7 8 15 8" }
        }
    }
}

#[component]
pub fn IconUpload(props: IconProps) -> Element {
    rsx! {
        svg { width: "{props.size}", height: "{props.size}", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "1.75", stroke_linecap: "round", stroke_linejoin: "round",
            path { d: "M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4" }
            polyline { points: "17 8 12 3 7 8" }
            line { x1: "12", y1: "3", x2: "12", y2: "15" }
        }
    }
}

#[component]
pub fn IconDownload(props: IconProps) -> Element {
    rsx! {
        svg { width: "{props.size}", height: "{props.size}", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "1.75", stroke_linecap: "round", stroke_linejoin: "round",
            path { d: "M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4" }
            polyline { points: "7 10 12 15 17 10" }
            line { x1: "12", y1: "15", x2: "12", y2: "3" }
        }
    }
}

#[component]
pub fn IconVolume(props: IconProps) -> Element {
    rsx! {
        svg { width: "{props.size}", height: "{props.size}", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "1.75", stroke_linecap: "round", stroke_linejoin: "round",
            polygon { points: "11 5 6 9 2 9 2 15 6 15 11 19 11 5" }
            path { d: "M15.5 8.5a5 5 0 0 1 0 7" }
            path { d: "M18.8 5.2a9.5 9.5 0 0 1 0 13.6" }
        }
    }
}

#[component]
pub fn IconNetwork(props: IconProps) -> Element {
    rsx! {
        svg { width: "{props.size}", height: "{props.size}", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "1.75", stroke_linecap: "round", stroke_linejoin: "round",
            rect { x: "9", y: "3", width: "6", height: "5", rx: "1" }
            rect { x: "2", y: "16", width: "6", height: "5", rx: "1" }
            rect { x: "16", y: "16", width: "6", height: "5", rx: "1" }
            path { d: "M12 8v4m0 0H5v4m7-4h7v4" }
        }
    }
}

#[component]
pub fn IconKey(props: IconProps) -> Element {
    rsx! {
        svg { width: "{props.size}", height: "{props.size}", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "1.75", stroke_linecap: "round", stroke_linejoin: "round",
            circle { cx: "7.5", cy: "15.5", r: "4.5" }
            path { d: "M21 2l-9.6 9.6" }
            path { d: "M15.5 7.5l3 3L22 7l-3-3" }
        }
    }
}

#[component]
pub fn IconActivity(props: IconProps) -> Element {
    rsx! {
        svg { width: "{props.size}", height: "{props.size}", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "1.75", stroke_linecap: "round", stroke_linejoin: "round",
            polyline { points: "22 12 18 12 15 21 9 3 6 12 2 12" }
        }
    }
}

#[component]
pub fn IconPalette(props: IconProps) -> Element {
    rsx! {
        svg { width: "{props.size}", height: "{props.size}", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "1.75", stroke_linecap: "round", stroke_linejoin: "round",
            path { d: "M12 3a9 9 0 0 0 0 18h1.5a2.5 2.5 0 0 0 0-5H12a2 2 0 0 1 0-4h4a5 5 0 0 0 5-5 9 9 0 0 0-9-4Z" }
            circle { cx: "7.5", cy: "10.5", r: "1" }
            circle { cx: "11.5", cy: "7.5", r: "1" }
            circle { cx: "16", cy: "9.5", r: "1" }
        }
    }
}

#[component]
pub fn IconFilter(props: IconProps) -> Element {
    rsx! {
        svg { width: "{props.size}", height: "{props.size}", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "1.75", stroke_linecap: "round", stroke_linejoin: "round",
            polygon { points: "22 3 2 3 10 12.5 10 19 14 21 14 12.5 22 3" }
        }
    }
}

#[component]
pub fn IconCheck(props: IconProps) -> Element {
    rsx! {
        svg { width: "{props.size}", height: "{props.size}", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "2", stroke_linecap: "round", stroke_linejoin: "round",
            polyline { points: "20 6 9 17 4 12" }
        }
    }
}

#[component]
pub fn IconPuzzle(props: IconProps) -> Element {
    rsx! {
        svg { width: "{props.size}", height: "{props.size}", view_box: "0 0 24 24", fill: "none", stroke: "currentColor", stroke_width: "1.75", stroke_linecap: "round", stroke_linejoin: "round",
            path { d: "M19.4 12.6a2.4 2.4 0 0 0-2.4-2.4H15V7.5a1.5 1.5 0 0 0-1.5-1.5h-1.8a2.2 2.2 0 1 1-4.4 0H5.5A1.5 1.5 0 0 0 4 7.5v2.7h1.8a2.2 2.2 0 1 1 0 4.4H4v3.9A1.5 1.5 0 0 0 5.5 20h12a1.5 1.5 0 0 0 1.5-1.5V15h.4a2.4 2.4 0 0 0 0-2.4Z" }
        }
    }
}
