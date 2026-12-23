/// Single source of truth for all browser keybindings.
///
/// To add a new keybinding:
/// 1. Add a variant to `KeyAction` (if it's a new action).
/// 2. Add a rule in `BINDINGS` below.
/// 3. Handle the variant in `main.rs::handle_action`.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyAction {
    NewTab,
    CloseTabOrWindow,
    CloseWindow,
    NextTab,
    PrevTab,
    SwitchTab(usize),
    OpenCommandBar,
    Reload,
    GoBack,
    GoForward,
    ToggleFullscreen,
    Escape,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Modifiers {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
}

impl Modifiers {
    pub const NONE: Self = Self {
        ctrl: false,
        shift: false,
        alt: false,
    };
    pub const CTRL: Self = Self {
        ctrl: true,
        shift: false,
        alt: false,
    };
    pub const CTRL_SHIFT: Self = Self {
        ctrl: true,
        shift: true,
        alt: false,
    };
    pub const ALT: Self = Self {
        ctrl: false,
        shift: false,
        alt: true,
    };
}

/// Platform-independent virtual key codes matching Windows VK_* values.
#[allow(dead_code)]
pub mod vk {
    pub const TAB: u32 = 0x09;
    pub const ESCAPE: u32 = 0x1B;
    pub const LEFT: u32 = 0x25;
    pub const RIGHT: u32 = 0x27;

    pub const NUM_1: u32 = 0x31;
    pub const NUM_2: u32 = 0x32;
    pub const NUM_3: u32 = 0x33;
    pub const NUM_4: u32 = 0x34;
    pub const NUM_5: u32 = 0x35;
    pub const NUM_6: u32 = 0x36;
    pub const NUM_7: u32 = 0x37;
    pub const NUM_8: u32 = 0x38;
    pub const NUM_9: u32 = 0x39;

    pub const K: u32 = 0x4B;
    pub const L: u32 = 0x4C;
    pub const N: u32 = 0x4E;
    pub const R: u32 = 0x52;
    pub const T: u32 = 0x54;
    pub const W: u32 = 0x57;

    pub const F5: u32 = 0x74;
    pub const F11: u32 = 0x7A;
}

pub struct Binding {
    pub mods: Modifiers,
    pub key: u32,
    pub action: KeyAction,
}

/// Edit this table to customize or add keybindings.
pub const BINDINGS: &[Binding] = &[
    // Tabs / Windows
    Binding {
        mods: Modifiers::CTRL,
        key: vk::N,
        action: KeyAction::NewTab,
    },
    Binding {
        mods: Modifiers::CTRL,
        key: vk::T,
        action: KeyAction::NewTab,
    },
    Binding {
        mods: Modifiers::CTRL,
        key: vk::W,
        action: KeyAction::CloseTabOrWindow,
    },
    Binding {
        mods: Modifiers::CTRL_SHIFT,
        key: vk::W,
        action: KeyAction::CloseWindow,
    },
    Binding {
        mods: Modifiers::CTRL,
        key: vk::TAB,
        action: KeyAction::NextTab,
    },
    Binding {
        mods: Modifiers::CTRL_SHIFT,
        key: vk::TAB,
        action: KeyAction::PrevTab,
    },
    // Direct hidden tab jump: Ctrl+1..9
    Binding {
        mods: Modifiers::CTRL,
        key: vk::NUM_1,
        action: KeyAction::SwitchTab(0),
    },
    Binding {
        mods: Modifiers::CTRL,
        key: vk::NUM_2,
        action: KeyAction::SwitchTab(1),
    },
    Binding {
        mods: Modifiers::CTRL,
        key: vk::NUM_3,
        action: KeyAction::SwitchTab(2),
    },
    Binding {
        mods: Modifiers::CTRL,
        key: vk::NUM_4,
        action: KeyAction::SwitchTab(3),
    },
    Binding {
        mods: Modifiers::CTRL,
        key: vk::NUM_5,
        action: KeyAction::SwitchTab(4),
    },
    Binding {
        mods: Modifiers::CTRL,
        key: vk::NUM_6,
        action: KeyAction::SwitchTab(5),
    },
    Binding {
        mods: Modifiers::CTRL,
        key: vk::NUM_7,
        action: KeyAction::SwitchTab(6),
    },
    Binding {
        mods: Modifiers::CTRL,
        key: vk::NUM_8,
        action: KeyAction::SwitchTab(7),
    },
    Binding {
        mods: Modifiers::CTRL,
        key: vk::NUM_9,
        action: KeyAction::SwitchTab(8),
    },
    // Command bar / Google search
    Binding {
        mods: Modifiers::CTRL,
        key: vk::L,
        action: KeyAction::OpenCommandBar,
    },
    Binding {
        mods: Modifiers::CTRL,
        key: vk::K,
        action: KeyAction::OpenCommandBar,
    },
    // Navigation
    Binding {
        mods: Modifiers::CTRL,
        key: vk::R,
        action: KeyAction::Reload,
    },
    Binding {
        mods: Modifiers::NONE,
        key: vk::F5,
        action: KeyAction::Reload,
    },
    Binding {
        mods: Modifiers::ALT,
        key: vk::LEFT,
        action: KeyAction::GoBack,
    },
    Binding {
        mods: Modifiers::ALT,
        key: vk::RIGHT,
        action: KeyAction::GoForward,
    },
    // Window
    Binding {
        mods: Modifiers::NONE,
        key: vk::F11,
        action: KeyAction::ToggleFullscreen,
    },
    Binding {
        mods: Modifiers::NONE,
        key: vk::ESCAPE,
        action: KeyAction::Escape,
    },
];

pub fn resolve(mods: Modifiers, key: u32) -> Option<KeyAction> {
    BINDINGS
        .iter()
        .find(|b| b.mods == mods && b.key == key)
        .map(|b| b.action)
}
