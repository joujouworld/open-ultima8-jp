//! Japanese localization: an external translation table (`ja.tsv` beside the
//! executable, falling back to the copy embedded from `assets/ja.tsv`) maps English
//! script text to Japanese. Exact matches win; otherwise fragments are replaced
//! (longest first, on word boundaries), so lines the scripts build by concatenation
//! (a name or a number spliced in, say) still translate. Only display text is
//! translated: conversation answers keep their English form, so scripts comparing
//! them keep working. The viewer's own UI text goes through [`ui`].
use std::sync::OnceLock;

static EMBEDDED: &str = include_str!("../assets/ja.tsv");

fn unescape(s: &str) -> String {
    s.replace("\\t", "\t").replace("\\n", "\n")
}

fn table() -> &'static Vec<(String, String)> {
    static TABLE: OnceLock<Vec<(String, String)>> = OnceLock::new();
    TABLE.get_or_init(|| {
        let external = std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(|dir| dir.join("ja.tsv")))
            .and_then(|path| std::fs::read_to_string(path).ok());
        let mut rows: Vec<(String, String)> = external
            .as_deref()
            .unwrap_or(EMBEDDED)
            .lines()
            .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
            .filter_map(|l| l.split_once('\t'))
            .map(|(en, ja)| (unescape(en.trim()), unescape(ja.trim())))
            .filter(|(en, ja)| !en.is_empty() && !ja.is_empty())
            .collect();
        // Longest keys first, so fragment replacement prefers the most specific match.
        rows.sort_by_key(|(en, _)| std::cmp::Reverse(en.len()));
        rows
    })
}

/// Replace every occurrence of `en` in `out` that sits on a word boundary: not
/// flanked by a letter or digit on a side where `en` itself starts/ends with one
/// (so "door" does not hit inside "doors", but "Hello there," still matches
/// before a spliced-in name).
fn replace_bounded(out: &str, en: &str, ja: &str) -> String {
    let mut result = String::with_capacity(out.len());
    let mut rest = out;
    while let Some(i) = rest.find(en) {
        let before_ok = !en.chars().next().is_some_and(|c| c.is_alphanumeric())
            || !rest[..i].chars().next_back().is_some_and(|c| c.is_alphanumeric());
        let after = &rest[i + en.len()..];
        let after_ok = !en.chars().next_back().is_some_and(|c| c.is_alphanumeric())
            || !after.chars().next().is_some_and(|c| c.is_alphanumeric());
        if before_ok && after_ok {
            result.push_str(&rest[..i]);
            result.push_str(ja);
            rest = after;
        } else {
            let step = i + en.chars().next().map_or(1, |c| c.len_utf8());
            result.push_str(&rest[..step]);
            rest = &rest[step..];
        }
    }
    result.push_str(rest);
    result
}

/// `text` in Japanese where the table covers it, else unchanged.
pub fn translate(text: &str) -> String {
    let trimmed = text.trim();
    if let Some((_, ja)) = table().iter().find(|(en, _)| en == trimmed) {
        return ja.clone();
    }
    let mut out = text.to_string();
    for (en, ja) in table() {
        // Very short keys ("bye", "s") are exact-match only; as fragments they
        // would hit inside unrelated words even on boundaries.
        if en.len() >= 6 && out.contains(en.as_str()) {
            out = replace_bounded(&out, en, ja);
        }
    }
    // Short spliced fragments the pass above skips ("I am " + a name, say):
    // only when nothing has translated yet, and only at the very start or end
    // of the line, so a short word inside an unrelated sentence is left alone.
    // Function words whose table entry only makes sense in one fixed phrase
    // ("the" -> 第, "with" -> 、残り) never take part.
    if !has_japanese(&out) {
        const SKIP: &[&str] = &["the", "of", "with", "use", "uses", "s", "none", "well"];
        for (en, ja) in table() {
            if en.len() < 3 || en.len() >= 6 || SKIP.contains(&en.as_str()) {
                continue;
            }
            if let Some(rest) = out.strip_prefix(en.as_str()) {
                if rest.starts_with(' ') {
                    out = format!("{ja}{rest}");
                    break;
                }
            }
            if let Some(head) = out.strip_suffix(en.as_str()) {
                if head.ends_with(' ') {
                    out = format!("{head}{ja}");
                    break;
                }
            }
        }
    }
    out
}

/// Does `text` hold Japanese (kana, kanji, or full-width punctuation)?
pub fn has_japanese(text: &str) -> bool {
    text.chars().any(|c| matches!(c, '\u{3000}'..='\u{30ff}' | '\u{4e00}'..='\u{9fff}' | '\u{ff00}'..='\u{ffef}'))
}

/// The viewer's own UI text (settings panel, keys list, notices) in Japanese.
/// Anything not listed (song names, numbers, key names) passes through.
pub fn ui(text: &str) -> String {
    let t = text.trim();
    if let Some(ja) = UI.iter().find(|(en, _)| *en == t).map(|(_, ja)| *ja) {
        return ja.to_string();
    }
    // Values with a suffix the viewer appends.
    for (suffix, ja_suffix) in [(" (auto)", "（自動）"), (" (on restart)", "（再起動後）")] {
        if let Some(head) = t.strip_suffix(suffix) {
            return format!("{}{}", ui(head), ja_suffix);
        }
    }
    text.to_string()
}

static UI: &[(&str, &str)] = &[
    // Panel title and tabs.
    ("Settings", "設定"),
    ("Cheats", "チート"),
    ("Graphics", "画面"),
    ("Sound", "音声"),
    ("Controls", "操作"),
    ("Game", "ゲーム"),
    ("Keys", "キー一覧"),
    ("Not available here (no sound device found?)", "ここでは利用できません（音声デバイスが見つかりません）"),
    ("Up, Down: scroll   Tab, Q, E: other tabs   Esc: close", "上下：スクロール　Tab・Q・E：タブ切替　Esc：閉じる"),
    ("Up, Down: choose   Left, Right: change   Tab, Q, E: tabs   Esc: close", "上下：選択　左右：変更　Tab・Q・E：タブ　Esc：閉じる"),
    ("Up, Down: choose   Left, Right: step   Type a number   Enter: do   Esc: close", "上下：選択　左右：増減　数字入力　Enter：実行　Esc：閉じる"),
    // Setting labels.
    ("Upscaler", "拡大方式"),
    ("Menu and text size", "メニュー・文字の大きさ"),
    ("Zoom", "ズーム"),
    ("Full screen", "フルスクリーン"),
    ("Brightness", "明るさ"),
    ("Colour correction", "色補正"),
    ("Enhanced lighting", "照明強化"),
    ("Lighting strength", "照明の強さ"),
    ("Smooth camera", "なめらかカメラ"),
    ("Show frame time in title bar", "タイトルバーにフレーム時間表示"),
    ("Music", "音楽"),
    ("Soundtrack", "サウンドトラック"),
    ("Music volume", "音楽の音量"),
    ("Song", "曲"),
    ("Sound effects", "効果音"),
    ("Effects volume", "効果音の音量"),
    ("Footsteps", "足音"),
    ("Voices", "音声"),
    ("Voice volume", "音声の音量"),
    ("Ambient sounds", "環境音"),
    ("Mouse buttons", "マウスボタン"),
    ("Controller", "コントローラー"),
    ("Pointer speed", "ポインター速度"),
    ("Stick deadzone", "スティックのデッドゾーン"),
    ("Walk with", "移動スティック"),
    ("Movement response", "移動の反応"),
    ("Responsive", "きびきび"),
    ("Original", "オリジナル"),
    ("Touch screen buttons", "タッチ画面ボタン"),
    ("Dialogue choices", "会話の選択肢"),
    ("Speech font", "台詞のフォント"),
    ("Speech text size", "台詞の文字サイズ"),
    ("See inside buildings", "建物の中を見る"),
    ("Roofs", "屋根"),
    ("Camera", "カメラ"),
    ("Restored content", "復元コンテンツ"),
    ("Climbing", "登る動作"),
    ("Containers", "容器"),
    ("Show game in Discord status", "Discordステータスに表示"),
    ("Show hidden editor objects", "隠しエディターオブジェクト表示"),
    ("Language", "言語"),
    // Setting values.
    ("On", "オン"),
    ("Off", "オフ"),
    ("No SoundFont", "SoundFontなし"),
    ("No voice pack", "音声パックなし"),
    ("Original only", "オリジナルのみ"),
    ("Original", "オリジナル"),
    ("Remade", "リメイク版"),
    ("None", "なし"),
    ("Left-handed", "左利き用"),
    ("Right-handed", "右利き用"),
    ("Left stick", "左スティック"),
    ("Right stick", "右スティック"),
    ("Classic", "クラシック"),
    ("Numbered", "番号付き"),
    ("Clear", "読みやすい"),
    ("Small", "小"),
    ("Medium", "中"),
    ("Large", "大"),
    ("Huge", "特大"),
    ("Shown", "表示"),
    ("Hidden", "非表示"),
    ("Follow the Avatar", "アバタールに追従"),
    ("Free", "フリー"),
    ("Enhanced", "強化版"),
    ("English", "英語"),
    // Keys list headings and descriptions (key names stay as they are).
    ("Keyboard", "キーボード"),
    ("Mouse", "マウス"),
    ("Touch", "タッチ"),
    ("walk (Shift runs)", "歩く（Shiftで走る）"),
    ("jump", "ジャンプ"),
    ("weapon out or away", "武器を構える／しまう"),
    ("backpack / paperdoll", "バックパック／装備画面"),
    ("the diary: save and load", "日記：セーブとロード"),
    ("pick a reply", "返答を選ぶ"),
    ("the game menu", "ゲームメニュー"),
    ("put away pages and speech", "ページと台詞を閉じる"),
    ("turn a book's pages", "本のページをめくる"),
    ("these settings", "この設定画面"),
    ("camera back to the Avatar", "カメラをアバタールへ戻す"),
    ("quick save / quick load", "クイックセーブ／クイックロード"),
    ("brightness", "明るさ"),
    ("zoom", "ズーム"),
    ("music / sound effects on or off", "音楽／効果音のオン・オフ"),
    ("next / previous song", "次／前の曲"),
    ("swap the mouse buttons", "マウスボタンを入れ替え"),
    ("quit", "終了"),
    ("the cheat panel (Cheats on)", "チート画面（チート有効時）"),
    ("walk to the pointer (far: run)", "ポインターへ歩く（遠いと走る）"),
    ("one careful step", "慎重に一歩"),
    ("look / use", "見る／使う"),
    ("move a thing", "物を動かす"),
    ("walk backwards", "後ろ歩き"),
    ("block (while held)", "防御（押している間）"),
    ("swing", "振る"),
    ("kick", "蹴る"),
    ("pan the camera", "カメラをパン"),
    ("walk (lean further to run)", "歩く（大きく倒すと走る）"),
    ("move the pointer", "ポインターを動かす"),
    ("left button: look, use, drag, swing", "左ボタン：見る・使う・引く・振る"),
    ("use what's under the pointer", "ポインター下の物を使う"),
    ("walk to the pointer / jump", "ポインターへ歩く／ジャンプ"),
    ("put away pages; back in menus", "ページを閉じる／メニューで戻る"),
    ("backpack / paperdoll / weapon", "バックパック／装備画面／武器"),
    ("the game menu / the diary", "ゲームメニュー／日記"),
    ("recentre / pointer to the Avatar", "中央へ戻す／ポインターをアバタールへ"),
    ("walk; move the choice in menus", "歩く／メニューの選択移動"),
    ("drag a thing", "物を引く"),
    ("walk to the finger", "指の位置へ歩く"),
    ("jump, while walking", "歩きながらジャンプ"),
    ("the right button's tap", "右ボタンのタップ"),
    // Notices.
    ("Game saved.", "セーブしました。"),
    ("Couldn't save the game.", "セーブできませんでした。"),
    ("Game loaded.", "ロードしました。"),
    ("Not now.", "今はできません。"),
    ("It won't go there.", "そこには置けません。"),
    ("No backpack.", "バックパックがありません。"),
    ("Cheats are off (Settings, Game tab).", "チートはオフです（設定のゲームタブ）。"),
    ("Cheats off.", "チートをオフにしました。"),
    ("Cheats on: click the Avatar, or press ` for more.", "チート有効：アバタールをクリック、または ` キーで詳細。"),
    ("Restored content off.", "復元コンテンツをオフにしました。"),
    ("Restored content on: no longer the original game.", "復元コンテンツ有効：オリジナルとは異なる内容になります。"),
    ("Only English is installed.", "英語版のみインストールされています。"),
    ("The credits (STATIC/ECREDITS.DAT, QUOTES.DAT) are missing.", "クレジット（STATIC/ECREDITS.DAT、QUOTES.DAT）がありません。"),
    ("The menu art (STATIC/U8GUMPS.FLX) is missing.", "メニュー画像（STATIC/U8GUMPS.FLX）がありません。"),
    ("The film isn't in this copy of the game (STATIC/*.SKF).", "このコピーにはムービーがありません（STATIC/*.SKF）。"),
    ("No SoundFont found, so no music: see the README's Music part.", "SoundFontが見つからないため音楽は鳴りません。READMEの音楽の項を見てください。"),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_and_fragment_matches_translate() {
        assert_eq!(translate("Who are you? "), "あなたは誰ですか？");
        // A name spliced into the line by the script survives fragment replacement.
        assert!(translate("Hello there, ume.").contains("ume"));
        assert!(has_japanese(&translate("Hello there, ume.")));
        // A short spliced fragment at the line's start still translates.
        assert_eq!(translate("I am ume."), "私は ume.");
        assert_eq!(translate("the door"), "the 扉");
        assert_eq!(translate("Untranslated line."), "Untranslated line.");
        assert!(has_japanese("こんにちは"));
        assert!(!has_japanese("Hello"));
        assert_eq!(ui("Settings"), "設定");
        assert_eq!(ui("docks"), "docks");
    }
}
