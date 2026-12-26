//! The icon in the menu bar or the notification area, and the shortcut.

use crate::{pets::Entry, platform, settings::Settings};
use cat_cursor::{
    pet::Pet,
    render::{Renderer, unmultiply},
};
use global_hotkey::{
    GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState,
    hotkey::{Code, HotKey, Modifiers},
};
use std::error::Error;
use tray_icon::{
    Icon, TrayIcon, TrayIconBuilder, TrayIconEvent,
    menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu},
};

const SIZES: [u32; 6] = [60, 80, 100, 130, 160, 200];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    Show(bool),
    Replace(bool),
    Nest(bool),
    Sound(bool),
    Yarn(bool),
    Swipe(bool),
    Size(u32),
    Pet(String),
    /// Shows where pets go.
    PetsFolder,
    /// Puts the skill for making pets on the clipboard, or into a folder.
    CopySkill,
    ExportSkill,
    Quit,
}

/// Menu items of which one is checked.
struct Choice<T> {
    items: Vec<(T, CheckMenuItem)>,
}

impl<T: Clone + PartialEq> Choice<T> {
    fn new(options: impl IntoIterator<Item = (T, String)>, current: T) -> Self {
        let item = |(value, text): (T, String)| {
            let item = CheckMenuItem::new(text, true, value == current, None);
            (value, item)
        };
        Choice { items: options.into_iter().map(item).collect() }
    }

    fn menu(&self, title: &str) -> Result<Submenu, Box<dyn Error>> {
        let menu = Submenu::new(title, true);
        for (_, item) in &self.items {
            menu.append(item)?;
        }
        Ok(menu)
    }

    /// The option `event` picks, if it is one of these.
    fn pick(&self, event: &MenuEvent) -> Option<T> {
        let picked = &self.items.iter().find(|(_, item)| event.id == item.id())?.0;
        for (value, item) in &self.items {
            item.set_checked(value == picked);
        }
        Some(picked.clone())
    }
}

pub struct Tray {
    icon: TrayIcon,
    // Dropping it gives the shortcut up.
    _keys: Option<GlobalHotKeyManager>,
    show: CheckMenuItem,
    replace: CheckMenuItem,
    nest: CheckMenuItem,
    sound: CheckMenuItem,
    yarn: CheckMenuItem,
    swipe: CheckMenuItem,
    sizes: Choice<u32>,
    pets: Choice<String>,
    pets_menu: Submenu,
    pets_folder: MenuItem,
    copy_skill: MenuItem,
    export_skill: MenuItem,
    quit: MenuItem,
}

impl Tray {
    pub fn new(renderer: &mut Renderer, settings: &Settings, pets: Vec<Entry>, pet: &Pet) -> Result<Self, Box<dyn Error>> {
        TrayIconEvent::set_event_handler(Some(|event| {
            // It comes before the menu shows, on the same thread.
            if let TrayIconEvent::Click { .. } = event {
                platform::before_menu();
            }
        }));
        let shortcut = if cfg!(target_os = "macos") { "⌃⌥C" } else { "Ctrl+Alt+C" };
        let show = CheckMenuItem::new(format!("显示小猫（{shortcut}）"), true, true, None);
        let replace = CheckMenuItem::new("用小圆点代替箭头", true, settings.replace, None);
        let yarn = CheckMenuItem::new("拖动时玩毛线球", true, settings.yarn, None);
        let sound = CheckMenuItem::new("动作音效", true, settings.sound, None);
        let swipe = CheckMenuItem::new("左右快滑回窝", true, settings.swipe_to_nest, None);
        let nest = CheckMenuItem::new("回窝休息", true, false, None);
        let sizes = Choice::new(SIZES.map(|size| (size, format!("{size}%"))), settings.size);
        let pets = pet_items(pets, &settings.pet);
        let pets_menu = pets.menu("宠物")?;
        let pets_folder = MenuItem::new("打开宠物文件夹", true, None);
        let copy_skill = MenuItem::new("复制 AI 提示词", true, None);
        let export_skill = MenuItem::new("导出 AI 技能", true, None);
        pets_menu.append_items(&[&PredefinedMenuItem::separator(), &pets_folder, &copy_skill, &export_skill])?;
        let quit = MenuItem::new("退出", true, None);
        let menu = Menu::with_items(&[
            &show,
            &replace,
            &nest,
            &swipe,
            &yarn,
            &sound,
            &PredefinedMenuItem::separator(),
            &pets_menu,
            &sizes.menu("大小")?,
            &PredefinedMenuItem::separator(),
            &quit,
        ])?;
        let builder = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_tooltip("PawCursor")
            .with_icon(portrait(renderer, pet)?);
        #[cfg(target_os = "linux")]
        let builder = builder.with_id("pawcursor").with_title("PawCursor");
        let icon = builder.build()?;
        // Another app may have the shortcut; the menu still works then.
        let keys = GlobalHotKeyManager::new()
            .ok()
            .filter(|keys| keys.register(HotKey::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::KeyC)).is_ok());
        Ok(Tray {
            icon,
            _keys: keys,
            show,
            replace,
            nest,
            sound,
            yarn,
            swipe,
            sizes,
            pets,
            pets_menu,
            pets_folder,
            copy_skill,
            export_skill,
            quit,
        })
    }

    pub fn set_resting(&self, resting: bool) {
        self.nest.set_checked(resting);
    }

    pub fn next(&self) -> Option<Command> {
        while let Ok(event) = GlobalHotKeyEvent::receiver().try_recv() {
            if event.state == HotKeyState::Pressed {
                self.show.set_checked(!self.show.is_checked());
                return Some(Command::Show(self.show.is_checked()));
            }
        }
        while let Ok(event) = MenuEvent::receiver().try_recv() {
            if event.id == self.show.id() {
                return Some(Command::Show(self.show.is_checked()));
            } else if event.id == self.replace.id() {
                return Some(Command::Replace(self.replace.is_checked()));
            } else if event.id == self.yarn.id() {
                return Some(Command::Yarn(self.yarn.is_checked()));
            } else if event.id == self.sound.id() {
                return Some(Command::Sound(self.sound.is_checked()));
            } else if event.id == self.swipe.id() {
                return Some(Command::Swipe(self.swipe.is_checked()));
            } else if event.id == self.nest.id() {
                return Some(Command::Nest(self.nest.is_checked()));
            } else if event.id == self.quit.id() {
                return Some(Command::Quit);
            } else if let Some(size) = self.sizes.pick(&event) {
                return Some(Command::Size(size));
            } else if let Some(pet) = self.pets.pick(&event) {
                return Some(Command::Pet(pet));
            } else if event.id == self.pets_folder.id() {
                return Some(Command::PetsFolder);
            } else if event.id == self.copy_skill.id() {
                return Some(Command::CopySkill);
            } else if event.id == self.export_skill.id() {
                return Some(Command::ExportSkill);
            }
        }
        None
    }

    /// Shows `pet`, which the renderer has the images of.
    pub fn set_pet(&self, renderer: &mut Renderer, pet: &Pet) -> Result<(), Box<dyn Error>> {
        Ok(self.icon.set_icon(Some(portrait(renderer, pet)?))?)
    }

    /// Offers other pets than before.
    pub fn set_pets(&mut self, pets: Vec<Entry>, current: &str) -> Result<(), Box<dyn Error>> {
        for (_, item) in self.pets.items.drain(..) {
            self.pets_menu.remove(&item)?;
        }
        self.pets = pet_items(pets, current);
        for (i, (_, item)) in self.pets.items.iter().enumerate() {
            self.pets_menu.insert(item, i)?;
        }
        Ok(())
    }
}

fn pet_items(pets: Vec<Entry>, current: &str) -> Choice<String> {
    let broken: Vec<bool> = pets.iter().map(|pet| pet.name.is_none()).collect();
    let label = |pet: Entry| {
        let label = pet.name.unwrap_or_else(|| format!("{}（格式有误）", pet.id));
        // A single one would underline the letter after it.
        (pet.id, label.replace('&', "&&"))
    };
    let choice = Choice::new(pets.into_iter().map(label), current.to_string());
    for ((_, item), broken) in choice.items.iter().zip(broken) {
        item.set_enabled(!broken);
    }
    choice
}

/// The pet's head, framed cleanly with native menu-bar / tray padding.
fn portrait(renderer: &mut Renderer, pet: &Pet) -> Result<Icon, Box<dyn Error>> {
    const SIDE: u32 = 64;
    // `fitted` adds a few pixels of outline and soft edge around `FILL`, so these
    // keep the drawn height near 46/64 on macOS and 60/64 on Windows, as before.
    const FILL: f32 = if cfg!(target_os = "macos") { 39.8 } else { 52.0 };
    let mut pixels = renderer.fitted(&pet.icon(), FILL, SIDE)?;
    unmultiply(&mut pixels);
    Ok(Icon::from_rgba(pixels, SIDE, SIDE)?)
}
