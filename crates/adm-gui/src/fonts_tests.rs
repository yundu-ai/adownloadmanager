use super::*;
use crate::i18n::tr;
use eframe::egui::epaint::{Color32, FontId, Fonts};

#[test]
fn rejects_truncated_or_invalid_font_buffers() {
    assert!(!has_supported_outlines(&[], 0));
    assert!(!has_supported_outlines(b"not a font", 0));
    assert!(!has_supported_outlines(
        b"ttcf\x00\x01\x00\x00\x00\x00\x00\x00",
        0
    ));
}

fn synthetic_sfnt(sfnt_tag: &[u8; 4], outline_tag: &[u8; 4], units_per_em: u16) -> Vec<u8> {
    let tables: [(&[u8; 4], usize); 5] = [
        (b"head", 54),
        (b"hhea", 36),
        (b"maxp", 6),
        (b"cmap", 4),
        (outline_tag, 16),
    ];
    let header_len = 12 + tables.len() * 16;
    let total_len: usize = header_len + tables.iter().map(|(_, len)| *len).sum::<usize>();
    let mut buf = vec![0u8; total_len];
    buf[0..4].copy_from_slice(sfnt_tag);
    buf[4..6].copy_from_slice(&(tables.len() as u16).to_be_bytes());

    let mut data_off = header_len;
    for (i, (tag, len)) in tables.iter().enumerate() {
        let rec = 12 + i * 16;
        buf[rec..rec + 4].copy_from_slice(*tag);
        buf[rec + 8..rec + 12].copy_from_slice(&(data_off as u32).to_be_bytes());
        buf[rec + 12..rec + 16].copy_from_slice(&(*len as u32).to_be_bytes());
        if *tag == b"head" {
            buf[data_off + 18..data_off + 20].copy_from_slice(&units_per_em.to_be_bytes());
        }
        data_off += *len;
    }
    buf
}

#[test]
fn validates_outline_table_types_including_linux_cff2_variable_fonts() {
    assert!(has_supported_outlines(
        &synthetic_sfnt(b"OTTO", b"CFF2", 1000),
        0
    ));
    assert!(has_supported_outlines(
        &synthetic_sfnt(b"\x00\x01\x00\x00", b"glyf", 2048),
        0
    ));
    assert!(!has_supported_outlines(
        &synthetic_sfnt(b"\x00\x01\x00\x00", b"hvgl", 1000),
        0
    ));
    assert!(!has_supported_outlines(
        &synthetic_sfnt(b"OTTO", b"CFF2", 8),
        0
    ));
}

#[test]
fn parses_linux_fontconfig_candidates_with_zh_cn_filter_and_vf_index_mask() {
    let fc_match = "\
/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf\t0
/usr/share/fonts/google-noto-sans-cjk-vf-fonts/NotoSansCJK-VF.otf.ttc\t65538
/usr/share/fonts/google-noto-sans-cjk-vf-fonts/NotoSansCJK-VF.otf.ttc\t131074
/usr/share/fonts/truetype/wqy/wqy-microhei.ttc\t0
";
    let fc_list = "\
/usr/share/fonts/truetype/wqy/wqy-microhei.ttc\t0
/usr/share/fonts/google-noto-sans-cjk-vf-fonts/NotoSansCJK-VF.otf.ttc\t2
/home/user/.local/share/fonts/CustomSC.otf\t0
";

    let got = parse_fontconfig_candidates(fc_match, fc_list);
    assert_eq!(
        got,
        vec![
            FontCandidate::new(
                "/usr/share/fonts/google-noto-sans-cjk-vf-fonts/NotoSansCJK-VF.otf.ttc",
                2
            ),
            FontCandidate::new("/usr/share/fonts/truetype/wqy/wqy-microhei.ttc", 0),
            FontCandidate::new("/home/user/.local/share/fonts/CustomSC.otf", 0),
        ]
    );

    // When no zh-cn font is installed, Latin-only fc-match results are discarded.
    assert!(parse_fontconfig_candidates(fc_match, "").is_empty());
}

#[cfg(target_os = "macos")]
#[test]
fn rejects_apple_hvgl_only_pingfang_ui_font_and_out_of_bounds_ttc_index() {
    let hvgl_path =
        "/System/Library/PrivateFrameworks/FontServices.framework/Resources/Reserved/PingFangUI.ttc";
    if let Ok(bytes) = std::fs::read(hvgl_path) {
        assert!(
            !has_supported_outlines(&bytes, 0),
            "PingFangUI.ttc uses Apple hvgl outlines unsupported by ab_glyph"
        );
    }

    let stheiti_path = "/System/Library/Fonts/STHeiti Medium.ttc";
    if let Ok(bytes) = std::fs::read(stheiti_path) {
        assert!(has_supported_outlines(&bytes, 1));
        assert!(!has_supported_outlines(&bytes, 99));
    }
}

#[test]
fn loads_system_cjk_font_and_rasterizes_zh_cn_ui_glyphs() {
    let (defs, loaded) =
        build_cjk_font_definitions().expect("expected a compatible system CJK font on this OS");

    let prop_family = defs
        .families
        .get(&egui::FontFamily::Proportional)
        .expect("Proportional family missing");
    assert_eq!(prop_family.get(1).map(String::as_str), Some(CJK_FONT_NAME));

    let mono_family = defs
        .families
        .get(&egui::FontFamily::Monospace)
        .expect("Monospace family missing");
    assert!(mono_family.iter().any(|name| name == CJK_FONT_NAME));

    let fonts = Fonts::new(2.0, 4096, defs);
    let zh = tr("zh-CN");
    let sample_strings = [
        zh.common.app_title.as_str(),
        zh.toolbar.btn_new_task.as_str(),
        zh.toolbar.btn_media_stream.as_str(),
        zh.toolbar.btn_batch_io.as_str(),
        zh.toolbar.btn_grabber.as_str(),
        zh.sidebar.cat_all.as_str(),
        zh.sidebar.cat_active.as_str(),
        zh.sidebar.cat_queued.as_str(),
        zh.sidebar.cat_completed.as_str(),
        zh.sidebar.cat_paused.as_str(),
        zh.sidebar.queues_heading.as_str(),
        zh.table.empty_list_hint.as_str(),
        zh.progress.select_task_hint.as_str(),
        zh.progress.legend_active.as_str(),
        zh.toolbar.total_speed.as_str(),
        zh.progress.proxy_label.as_str(),
        zh.common.save_path_label.as_str(),
    ];

    for font_id in [FontId::proportional(14.0), FontId::monospace(14.0)] {
        for text in sample_strings {
            assert!(
                fonts.has_glyphs(&font_id, text),
                "loaded font {}[{}] missing glyph(s) in {text:?} for {font_id:?}",
                loaded.path.display(),
                loaded.index
            );
            let galley = fonts.layout_no_wrap(text.to_owned(), font_id.clone(), Color32::WHITE);
            let has_visible_cjk = galley.rows.iter().flat_map(|r| &r.glyphs).any(|g| {
                ('\u{4E00}'..='\u{9FFF}').contains(&g.chr) && !g.uv_rect.is_nothing()
            });
            assert!(
                has_visible_cjk,
                "loaded font {}[{}] produced empty outline for CJK text {text:?}",
                loaded.path.display(),
                loaded.index
            );
        }
    }
}

