//! Interface localization (standard/full).
//!
//! [`Language`] lists the supported interface languages. [`text`] returns
//! static UI copy, while [`action_label`] and [`action_sentence`] supply
//! localized text for action ids from the global registry. The chosen language
//! is stored under `language` in `settings.json`; `app.rs` reads and persists
//! it and passes text into sibling modules, so this module never references
//! `settings` or `actions`.

/// Key in `settings.json` holding the interface language.
pub const SETTING_KEY: &str = "language";

/// Supported interface languages.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Language {
    /// English (the default).
    #[default]
    English,
    /// Simplified Chinese.
    Chinese,
}

impl Language {
    /// Every supported language, in toggle order.
    pub const ALL: [Self; 2] = [Self::English, Self::Chinese];

    /// Returns the stable value stored in `settings.json`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::English => "en",
            Self::Chinese => "zh",
        }
    }

    /// Parses a stored value, accepting regional variants such as `zh-CN`.
    /// Returns `None` for unknown values so callers can fall back to the
    /// default language.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        if value == "en" || value.starts_with("en-") {
            Some(Self::English)
        } else if value == "zh" || value.starts_with("zh-") {
            Some(Self::Chinese)
        } else {
            None
        }
    }

    /// Returns the next language in the toggle cycle.
    #[must_use]
    pub const fn next(self) -> Self {
        match self {
            Self::English => Self::Chinese,
            Self::Chinese => Self::English,
        }
    }
}

/// Static interface text keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(usize)]
pub enum Text {
    /// Notes header title.
    Notes,
    /// Title input placeholder.
    TitlePlaceholder,
    /// Body input placeholder.
    BodyPlaceholder,
    /// Accessible label of the title input.
    NoteTitleAria,
    /// Accessible label of the body input.
    NoteBodyAria,
    /// Sidebar empty state.
    NoNotesYet,
    /// Display title of a note whose title is blank.
    Untitled,
    /// Editor empty state.
    SelectOrCreateNote,
    /// Error page heading.
    ErrorTitle,
    /// Error page retry button.
    ErrorRetry,
    /// Edit menu title.
    MenuEdit,
    /// View menu title.
    MenuView,
    /// Help menu title.
    MenuHelp,
    /// Command palette input placeholder.
    PalettePlaceholder,
    /// Command palette accessible label.
    PaletteAria,
    /// Command palette empty state.
    PaletteEmpty,
    /// Keybindings page title.
    KeybindingsTitle,
    /// Keybindings page back button.
    KeybindingsBack,
    /// Keybindings rebind button.
    KeybindingsRebind,
    /// Keybindings reset button.
    KeybindingsReset,
    /// Keybindings button while capturing a key.
    KeybindingsPressKey,
    /// Keybindings capture prompt; `{value}` is replaced with the action label.
    KeybindingsCapture,
    /// Keybindings error when the captured key needs a modifier.
    KeybindingsNeedsModifier,
    /// About page title.
    AboutTitle,
    /// About page version label.
    AboutVersion,
    /// About page license label.
    AboutLicense,
    /// About page build label.
    AboutBuild,
    /// About page back button.
    AboutBack,
    /// About page update checks label.
    AboutUpdateChecks,
    /// Update checks enabled state.
    AboutOn,
    /// Update checks disabled state.
    AboutOff,
    /// Update status before the first check.
    AboutNotChecked,
    /// Update status when checks are disabled.
    AboutUpdatesDisabled,
    /// Update status when the running version is current; `{value}` is the version.
    AboutUpToDate,
    /// Update status when a newer version exists; `{value}` is the latest version.
    AboutUpdateAvailable,
    /// Update status when a check fails; `{value}` is the error message.
    AboutUpdateFailed,
    /// Note save error; `{value}` is the underlying error.
    CouldNotSaveNote,
    /// Note create error; `{value}` is the underlying error.
    CouldNotCreateNote,
    /// Note delete error; `{value}` is the underlying error.
    CouldNotDeleteNote,
    /// Settings save error; `{value}` is the underlying error.
    CouldNotSaveSettings,
    /// Keybindings save error; `{value}` is the underlying error.
    CouldNotSaveKeybindings,
    /// Undo error; `{value}` is the underlying error.
    CouldNotUndo,
    /// Redo error; `{value}` is the underlying error.
    CouldNotRedo,
    /// Deep link to a missing note; `{value}` is the note id.
    DeepLinkUnknownNote,
    /// Deep link that does not match a supported route; `{value}` is the URL.
    DeepLinkUnsupported,
}

impl Text {
    /// Every text key, for completeness tests.
    pub const ALL: [Self; 45] = [
        Self::Notes,
        Self::TitlePlaceholder,
        Self::BodyPlaceholder,
        Self::NoteTitleAria,
        Self::NoteBodyAria,
        Self::NoNotesYet,
        Self::Untitled,
        Self::SelectOrCreateNote,
        Self::ErrorTitle,
        Self::ErrorRetry,
        Self::MenuEdit,
        Self::MenuView,
        Self::MenuHelp,
        Self::PalettePlaceholder,
        Self::PaletteAria,
        Self::PaletteEmpty,
        Self::KeybindingsTitle,
        Self::KeybindingsBack,
        Self::KeybindingsRebind,
        Self::KeybindingsReset,
        Self::KeybindingsPressKey,
        Self::KeybindingsCapture,
        Self::KeybindingsNeedsModifier,
        Self::AboutTitle,
        Self::AboutVersion,
        Self::AboutLicense,
        Self::AboutBuild,
        Self::AboutBack,
        Self::AboutUpdateChecks,
        Self::AboutOn,
        Self::AboutOff,
        Self::AboutNotChecked,
        Self::AboutUpdatesDisabled,
        Self::AboutUpToDate,
        Self::AboutUpdateAvailable,
        Self::AboutUpdateFailed,
        Self::CouldNotSaveNote,
        Self::CouldNotCreateNote,
        Self::CouldNotDeleteNote,
        Self::CouldNotSaveSettings,
        Self::CouldNotSaveKeybindings,
        Self::CouldNotUndo,
        Self::CouldNotRedo,
        Self::DeepLinkUnknownNote,
        Self::DeepLinkUnsupported,
    ];

    const fn pair(self) -> (&'static str, &'static str) {
        match self {
            Self::Notes => ("Notes", "笔记"),
            Self::TitlePlaceholder => ("Title", "标题"),
            Self::BodyPlaceholder => ("Content", "内容"),
            Self::NoteTitleAria => ("Note title", "笔记标题"),
            Self::NoteBodyAria => ("Note body", "笔记正文"),
            Self::NoNotesYet => ("No notes yet", "还没有笔记"),
            Self::Untitled => ("(Untitled)", "（未命名）"),
            Self::SelectOrCreateNote => ("Select or create a note", "选择或创建一条笔记"),
            Self::ErrorTitle => ("Could not load notes", "无法加载笔记"),
            Self::ErrorRetry => ("Retry", "重试"),
            Self::MenuEdit => ("Edit", "编辑"),
            Self::MenuView => ("View", "视图"),
            Self::MenuHelp => ("Help", "帮助"),
            Self::PalettePlaceholder => ("Type a command or search…", "输入命令或搜索…"),
            Self::PaletteAria => ("Command palette", "命令面板"),
            Self::PaletteEmpty => ("No matching commands", "没有匹配的命令"),
            Self::KeybindingsTitle => ("Keyboard Shortcuts", "键盘快捷键"),
            Self::KeybindingsBack | Self::AboutBack => ("Back", "返回"),
            Self::KeybindingsRebind => ("Rebind", "重新绑定"),
            Self::KeybindingsReset => ("Reset", "重置"),
            Self::KeybindingsPressKey => ("Press a key…", "请按键…"),
            Self::KeybindingsCapture => (
                "Press a new shortcut for {value}… (Esc cancels)",
                "为 {value} 按下新的快捷键…（Esc 取消）",
            ),
            Self::KeybindingsNeedsModifier => (
                "Add a modifier key (for example Ctrl or Cmd) or press a function key.",
                "请加上修饰键（例如 Ctrl 或 Cmd），或按功能键。",
            ),
            Self::AboutTitle => ("About", "关于"),
            Self::AboutVersion => ("Version", "版本"),
            Self::AboutLicense => ("License", "许可"),
            Self::AboutBuild => ("Build", "构建"),
            Self::AboutUpdateChecks => ("Update checks", "更新检查"),
            Self::AboutOn => ("On", "开"),
            Self::AboutOff => ("Off", "关"),
            Self::AboutNotChecked => ("Not checked yet", "尚未检查"),
            Self::AboutUpdatesDisabled => ("Update checks are off", "更新检查已关闭"),
            Self::AboutUpToDate => ("Up to date ({value})", "已是最新版本（{value}）"),
            Self::AboutUpdateAvailable => ("Update available: {value}", "有可用更新：{value}"),
            Self::AboutUpdateFailed => ("Update check failed: {value}", "更新检查失败：{value}"),
            Self::CouldNotSaveNote => ("Could not save note: {value}", "无法保存笔记：{value}"),
            Self::CouldNotCreateNote => ("Could not create note: {value}", "无法创建笔记：{value}"),
            Self::CouldNotDeleteNote => ("Could not delete note: {value}", "无法删除笔记：{value}"),
            Self::CouldNotSaveSettings => {
                ("Could not save settings: {value}", "无法保存设置：{value}")
            }
            Self::CouldNotSaveKeybindings => (
                "Could not save keybindings: {value}",
                "无法保存键位：{value}",
            ),
            Self::CouldNotUndo => ("Could not undo: {value}", "无法撤销：{value}"),
            Self::CouldNotRedo => ("Could not redo: {value}", "无法重做：{value}"),
            Self::DeepLinkUnknownNote => ("Note {value} not found", "找不到笔记 {value}"),
            Self::DeepLinkUnsupported => ("Unsupported link: {value}", "不支持的链接：{value}"),
        }
    }
}

/// Returns the localized text for `key`.
#[must_use]
pub fn text(language: Language, key: Text) -> &'static str {
    let (english, chinese) = key.pair();
    match language {
        Language::English => english,
        Language::Chinese => chinese,
    }
}

/// Returns the localized text for `key` with `{value}` replaced.
///
/// Templates without `{value}` are returned unchanged.
#[must_use]
pub fn with(language: Language, key: Text, value: &str) -> String {
    text(language, key).replace("{value}", value)
}

struct ActionText {
    id: &'static str,
    english_label: &'static str,
    english_sentence: &'static str,
    chinese_label: &'static str,
    chinese_sentence: &'static str,
}

const ACTION_TEXTS: &[ActionText] = &[
    ActionText {
        id: "new-note",
        english_label: "New Note",
        english_sentence: "Create a new note",
        chinese_label: "新建笔记",
        chinese_sentence: "创建一条新笔记",
    },
    ActionText {
        id: "delete-note",
        english_label: "Delete Note",
        english_sentence: "Delete the selected note",
        chinese_label: "删除笔记",
        chinese_sentence: "删除选中的笔记",
    },
    ActionText {
        id: "toggle-theme",
        english_label: "Toggle Theme",
        english_sentence: "Switch between light and dark appearance",
        chinese_label: "切换主题",
        chinese_sentence: "在明暗外观之间切换",
    },
    ActionText {
        id: "quit",
        english_label: "Quit",
        english_sentence: "Quit the application",
        chinese_label: "退出",
        chinese_sentence: "退出应用",
    },
    ActionText {
        id: "open-palette",
        english_label: "Command Palette",
        english_sentence: "Open the command palette",
        chinese_label: "命令面板",
        chinese_sentence: "打开命令面板",
    },
    ActionText {
        id: "close-palette",
        english_label: "Close Command Palette",
        english_sentence: "Close the command palette",
        chinese_label: "关闭命令面板",
        chinese_sentence: "关闭命令面板",
    },
    ActionText {
        id: "open-keybindings",
        english_label: "Keyboard Shortcuts",
        english_sentence: "Customize keyboard shortcuts",
        chinese_label: "键盘快捷键",
        chinese_sentence: "自定义键盘快捷键",
    },
    ActionText {
        id: "undo",
        english_label: "Undo",
        english_sentence: "Undo the last change",
        chinese_label: "撤销",
        chinese_sentence: "撤销上一步更改",
    },
    ActionText {
        id: "redo",
        english_label: "Redo",
        english_sentence: "Redo the last undone change",
        chinese_label: "重做",
        chinese_sentence: "重做上一步撤销的更改",
    },
    ActionText {
        id: "toggle-language",
        english_label: "Switch Language",
        english_sentence: "Switch the interface language",
        chinese_label: "切换语言",
        chinese_sentence: "切换界面语言",
    },
    ActionText {
        id: "open-about",
        english_label: "About",
        english_sentence: "Open the About page",
        chinese_label: "关于",
        chinese_sentence: "打开关于页面",
    },
    ActionText {
        id: "check-updates",
        english_label: "Check for Updates",
        english_sentence: "Check for application updates",
        chinese_label: "检查更新",
        chinese_sentence: "检查应用更新",
    },
];

fn action_text(id: &str) -> Option<&'static ActionText> {
    ACTION_TEXTS.iter().find(|entry| entry.id == id)
}

/// Returns every action id that has localized text.
pub fn action_ids() -> impl Iterator<Item = &'static str> {
    ACTION_TEXTS.iter().map(|entry| entry.id)
}

/// Returns the localized short label for an action id, or `None` when the
/// registry entry has no translation yet.
#[must_use]
pub fn action_label(language: Language, id: &str) -> Option<&'static str> {
    action_text(id).map(|entry| match language {
        Language::English => entry.english_label,
        Language::Chinese => entry.chinese_label,
    })
}

/// Returns the localized sentence for an action id, or `None` when the
/// registry entry has no translation yet.
#[must_use]
pub fn action_sentence(language: Language, id: &str) -> Option<&'static str> {
    action_text(id).map(|entry| match language {
        Language::English => entry.english_sentence,
        Language::Chinese => entry.chinese_sentence,
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn default_language_is_english_and_parse_round_trips() {
        assert_eq!(Language::default(), Language::English);
        assert_eq!(Language::English.as_str(), "en");
        assert_eq!(Language::Chinese.as_str(), "zh");
        assert_eq!(Language::parse("en"), Some(Language::English));
        assert_eq!(Language::parse("zh"), Some(Language::Chinese));
        assert_eq!(Language::parse("zh-CN"), Some(Language::Chinese));
        assert_eq!(Language::parse("en-US"), Some(Language::English));
        assert_eq!(Language::parse("fr"), None);
        assert_eq!(Language::English.next(), Language::Chinese);
        assert_eq!(Language::Chinese.next(), Language::English);
    }

    #[test]
    fn every_text_key_has_distinct_english_and_chinese_messages() {
        for key in Text::ALL {
            let english = text(Language::English, key);
            let chinese = text(Language::Chinese, key);
            assert_ne!(english, "", "{key:?} English message is empty");
            assert_ne!(chinese, "", "{key:?} Chinese message is empty");
            assert_ne!(english, chinese, "{key:?} should be localized");
        }
    }

    #[test]
    fn all_lists_every_variant_exactly_once_in_declaration_order() {
        // Declaring a new variant after the last one bumps its discriminant,
        // so this length check fails until `ALL` is extended with it.
        assert_eq!(Text::ALL.len(), Text::DeepLinkUnsupported as usize + 1);
        for (index, key) in Text::ALL.iter().enumerate() {
            assert_eq!(*key as usize, index, "{key:?} is out of order");
        }
        let mut seen: Vec<usize> = Text::ALL.iter().map(|key| *key as usize).collect();
        seen.sort_unstable();
        seen.dedup();
        assert_eq!(seen.len(), Text::ALL.len(), "Text::ALL has duplicates");
    }

    #[test]
    fn templates_substitute_the_value() {
        assert_eq!(
            with(Language::English, Text::CouldNotSaveNote, "disk full"),
            "Could not save note: disk full"
        );
        assert_eq!(
            with(Language::Chinese, Text::CouldNotSaveNote, "disk full"),
            "无法保存笔记：disk full"
        );
        assert_eq!(
            with(Language::English, Text::AboutUpdateAvailable, "1.2.3"),
            "Update available: 1.2.3"
        );
        assert_eq!(with(Language::English, Text::Notes, "unused"), "Notes");
    }

    #[test]
    fn action_texts_cover_both_languages_without_duplicates() {
        let mut ids: Vec<_> = ACTION_TEXTS.iter().map(|entry| entry.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), ACTION_TEXTS.len());

        for entry in ACTION_TEXTS {
            for value in [
                entry.english_label,
                entry.english_sentence,
                entry.chinese_label,
                entry.chinese_sentence,
            ] {
                assert_ne!(value, "", "{} has an empty message", entry.id);
            }
            assert_ne!(
                entry.english_label, entry.chinese_label,
                "{} label",
                entry.id
            );
            assert_ne!(
                entry.english_sentence, entry.chinese_sentence,
                "{} sentence",
                entry.id
            );
        }
        assert_eq!(
            action_label(Language::Chinese, "new-note"),
            Some("新建笔记")
        );
        assert_eq!(
            action_sentence(Language::English, "new-note"),
            Some("Create a new note")
        );
        assert_eq!(action_label(Language::English, "missing"), None);
        assert_eq!(action_sentence(Language::English, "missing"), None);
    }
}
