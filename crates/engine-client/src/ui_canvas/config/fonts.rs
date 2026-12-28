// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::{Fields, IniError, fail, field};
use crate::ui_canvas::{FontRole, FontSource, FontStyles};
use std::path::{Component, Path};

pub(super) fn parse(
    fields: &mut Fields,
    source: &str,
    section: &str,
) -> Result<FontStyles, IniError> {
    let mut fonts = FontStyles::default();
    for (key, role) in [
        ("Font.Body", FontRole::Body),
        ("Font.Shortcut", FontRole::Shortcut),
        ("Font.Funds", FontRole::Funds),
        ("Font.Countdown", FontRole::Countdown),
        ("Font.Group", FontRole::Group),
    ] {
        let Some((line, list)) = field(fields, key) else {
            continue;
        };
        let mut faces = Vec::new();
        for item in list.split(',').map(str::trim) {
            let face = match item {
                "System" => FontSource::System,
                "GAME.FNT" => FontSource::Game,
                _ => {
                    let path = Path::new(item);
                    let supported =
                        path.extension()
                            .and_then(|ext| ext.to_str())
                            .is_some_and(|ext| {
                                ["ttf", "otf", "ttc"]
                                    .iter()
                                    .any(|t| ext.eq_ignore_ascii_case(t))
                            });
                    if !supported
                        || item.len() > 256
                        || item.contains([':', '\\'])
                        || path
                            .components()
                            .any(|p| !matches!(p, Component::Normal(_)))
                    {
                        return Err(fail(
                            source,
                            section,
                            line,
                            format!(
                                "invalid {key} font path, use a relative TTF, TTC or OTF, System or GAME.FNT"
                            ),
                        ));
                    }
                    FontSource::File(path.to_owned())
                }
            };
            if faces.len() >= 4 || faces.contains(&face) {
                return Err(fail(
                    source,
                    section,
                    line,
                    format!("{key} needs 1..=4 distinct faces"),
                ));
            }
            faces.push(face);
        }
        fonts.0.insert(role, faces);
    }
    Ok(fonts)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn font_roles_validate_independent_fallback_lists() {
        let read = |faces: &str| {
            let mut section = crate::ini::sections(
                "font.ini",
                &format!("[UiLayouts]\nFont.Body={faces}\nFont.Funds=GAME.FNT,System\nFont.Group=System,GAME.FNT"),
                1,
            )
            .unwrap()
            .pop()
            .unwrap();
            parse(&mut section.fields, "font.ini", "UiLayouts")
        };
        let result = read("fonts/regular.ttc,System").unwrap();
        assert_eq!(
            result.0[&FontRole::Funds],
            vec![FontSource::Game, FontSource::System]
        );
        assert_eq!(
            result.0[&FontRole::Group],
            vec![FontSource::System, FontSource::Game]
        );
        assert_eq!(
            result.0[&FontRole::Body][0],
            FontSource::File("fonts/regular.ttc".into())
        );
        for bad in [
            "",
            "/regular.ttf",
            "../x.otf",
            "fonts/../x.ttf",
            "D:/x.ttf",
            "text.ini",
            "System,System",
            "System,",
        ] {
            assert!(read(bad).is_err(), "{bad}");
        }
    }
}
