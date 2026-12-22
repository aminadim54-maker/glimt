//! Which folder of Start a program belongs in. Only what the Start menu tells about it is looked at: nothing is read here.

use crate::lang::t;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Folder {
    Games,
    Create,
    Office,
    Web,
    Media,
    Tools,
    Code,
    Windows,
}

impl Folder {
    /// The built-in ones, in the order they stand in.
    pub const ALL: [Folder; 8] = [Folder::Games, Folder::Create, Folder::Office, Folder::Web, Folder::Media, Folder::Tools, Folder::Code, Folder::Windows];

    /// What the file of the settings calls it.
    pub fn id(self) -> &'static str {
        ["games", "create", "office", "web", "media", "tools", "code", "windows"][self as usize]
    }

    pub fn name(self) -> &'static str {
        match self {
            Folder::Games => t("Dataspel"),
            Folder::Create => t("Skapa"),
            Folder::Office => t("Kontor"),
            Folder::Web => t("Webb och chatt"),
            Folder::Media => t("Musik och film"),
            Folder::Tools => t("Hjälpprogram"),
            Folder::Code => t("Kod"),
            Folder::Windows => "Windows",
        }
    }
}

/// The well-known programs, by the name of their file, their Store package, their id or the name shown. It is looked at before every guess from where a
/// program lies, and corrects it: Roblox Studio lies among Roblox's files.
const KNOWN: [(Folder, &str); 8] = [
    (Folder::Games, "steam.exe|epicgameslauncher.exe|riotclientservices.exe|leagueclient.exe|valorant.exe|galaxyclient.exe|ubisoftconnect.exe|upc.exe|ealauncher.exe|eadesktop.exe|origin.exe|battle.net.exe|battle.net launcher.exe|overwatch.exe|wow.exe|hearthstone.exe|diablo iv.exe|robloxplayerbeta.exe|robloxplayerlauncher.exe|com.roblox.player|roblox|robloxcorporation.roblox|minecraftlauncher.exe|minecraft.exe|microsoft.4297127d64ec6|microsoft.minecraftuwp|minecraft launcher|prismlauncher.exe|curseforge.exe|lunar client.exe|badlion client.exe|tlauncher.exe|modrinth app.exe|multimc.exe|atlauncher.exe|osu!.exe|genshinimpact.exe|geforcenow.exe|amazon games.exe|playnite.desktopapp.exe|heroic.exe|itch.exe|overwolf.exe|overwolflauncher.exe|faceit.exe|faceitclient.exe|medal.exe|vortex.exe|hd-player.exe|fishstrap.exe|bloxstrap.exe|microsoft.gamingapp|microsoft.xboxapp|microsoft.microsoftsolitairecollection|king.com.candycrushsaga|king.com.candycrushsodasaga"),
    (Folder::Create, "photoshop.exe|illustrator.exe|indesign.exe|adobe premiere pro.exe|afterfx.exe|lightroom.exe|blender.exe|blender-launcher.exe|inkscape.exe|krita.exe|paintdotnet.exe|figma.exe|canva.exe|canva|obs64.exe|obs studio|streamlabs desktop.exe|resolve.exe|capcut.exe|capcut|shotcut.exe|kdenlive.exe|handbrake.exe|audacity.exe|fl64.exe|reaper.exe|unity hub.exe|unity.exe|unrealeditor.exe|robloxstudiobeta.exe|robloxstudiolauncherbeta.exe|roblox studio|sketchup.exe|acad.exe|fusion360.exe|clipstudiopaint.exe|aseprite.exe|i_view64.exe|comfy desktop.exe|clipchamp.clipchamp|microsoft.mspaint"),
    (Folder::Office, "winword.exe|excel.exe|powerpnt.exe|outlook.exe|onenote.exe|msaccess.exe|mspub.exe|visio.exe|winproj.exe|olk.exe|setlang.exe|microsoft.outlookforwindows|microsoft.office.onenote|microsoft.windowscommunicationsapps|microsoft.todos|microsoft.microsoftstickynotes|microsoft.whiteboard|soffice.exe|swriter.exe|scalc.exe|simpress.exe|sdraw.exe|sbase.exe|smath.exe|wps.exe|acrobat.exe|acrord32.exe|foxitpdfreader.exe|sumatrapdf.exe|notion.exe|obsidian.exe|evernote.exe|thunderbird.exe"),
    (Folder::Web, "chrome.exe|msedge.exe|microsoft.microsoftedge.stable|firefox.exe|opera.exe|opera|opera gx|brave.exe|vivaldi.exe|arc.exe|mullvadbrowser.exe|discord.exe|com.squirrel.discord.discord|discord|slack.exe|com.squirrel.slack.slack|slack|ms-teams.exe|msteams|microsoftteams|zoom.exe|zoom|skype.exe|microsoft.skypeapp|telegram.exe|telegrammessengerllp.telegramdesktop|5319275a.whatsappdesktop|whatsapp|signal.exe|messenger|element.exe|viber.exe|wechat.exe|ts3client_win64.exe|microsoft.copilot|microsoft.microsoftofficehub|copilot|openai.chatgpt-desktop|chatgpt|claude.exe|claude"),
    (Folder::Media, "spotify.exe|spotifyab.spotifymusic|spotify|vlc.exe|itunes.exe|apple.itunes|appleinc.itunes|appleinc.applemusicwin|appleinc.appletvwin|microsoft.zunemusic|microsoft.zunevideo|wmplayer.exe|4df9e0f8.netflix|netflix|disney.37853fc22b2ce|disney+|amazonvideo.primevideo|prime video|mpc-hc64.exe|mpc-be64.exe|potplayermini64.exe|kodi.exe|plex.exe|foobar2000.exe|aimp.exe|musicbee.exe|winamp.exe|tidal.exe|deezer.exe|youtube|youtube music|twitch|tiktok"),
    (Folder::Tools, "7zfm.exe|winrar.exe|peazip.exe|notepad++.exe|everything.exe|powertoys.exe|sharex.exe|greenshot.exe|lightshot.exe|teamviewer.exe|anydesk.exe|parsecd.exe|ccleaner64.exe|mbam.exe|hwmonitor.exe|hwinfo64.exe|msiafterburner.exe|diskinfo64.exe|windirstat.exe|treesizefree.exe|qbittorrent.exe|utorrent.exe|filezilla.exe|dropbox.exe|googledrivefs.exe|onedrive.exe|microsoft.skydrive.desktop|appleinc.icloud|bitwarden.exe|1password.exe|keepass.exe|keepassxc.exe|nordvpn.exe|protonvpn.exe|protonvpn.launcher.exe|mullvad vpn.exe|voicemod.exe|lghub.exe|lghub_system_tray.exe|icue.exe|razer synapse|armoury crate|msi center|nvidia app.exe|nvidia geforce experience.exe|nvidiacorp.nvidiacontrolpanel|radeonsoftware.exe|realteksemiconductorcorp.realtekaudiocontrol|e046963f.lenovocompanion|a-volute.nahimic|a-volute.nahimiccompanion.nahimic|virtualbox.exe|vmware.exe|rainmeter.exe|flux.exe|wallpaper32.exe|wallpaper64.exe|wallpaper engine|microsoft.powerautomatedesktop|3ulauncher.exe|macrocreator.exe|macrorecorder.exe"),
    (Folder::Code, "code.exe|microsoft.visualstudiocode|devenv.exe|blend.exe|cursor.exe|idea64.exe|pycharm64.exe|webstorm64.exe|clion64.exe|rider64.exe|studio64.exe|sublime_text.exe|githubdesktop.exe|git-bash.exe|git-cmd.exe|git-gui.exe|python.exe|pythonw.exe|node.exe|docker desktop.exe|postman.exe|putty.exe|winscp.exe|cmake-gui.exe|arduino ide.exe|microsoft.windowsterminal|microsoft.powershell|pwsh.exe|microsoft.windows.devhome"),
    (Folder::Windows, "microsoft.windowscalculator|microsoft.windowsnotepad|microsoft.paint|microsoft.screensketch|microsoft.windowscamera|microsoft.windowsalarms|microsoft.windowssoundrecorder|microsoft.windows.photos|microsoft.bingweather|microsoft.bingnews|microsoft.windowsmaps|microsoft.windowsstore|microsoft.windowsfeedbackhub|microsoft.gethelp|microsoft.getstarted|microsoft.yourphone|microsoftcorporationii.quickassist|microsoftcorporationii.microsoftfamily|microsoft.sechealthui|microsoft.6365217ce6eb4|microsoft.microsoftjournal|microsoft.mixedreality.portal|microsoft.people|microsoft.xboxgamingoverlay"),
];

/// Those whose names end with a version, and the consoles that makers of developers' tools put in Start under their own names.
const BEGINNINGS: [(Folder, &str); 12] = [(Folder::Create, "gimp-"), (Folder::Create, "godot"), (Folder::Code, "canonicalgrouplimited.ubuntu"), (Folder::Code, "developer command prompt for vs"), (Folder::Code, "developer powershell for vs"), (Folder::Code, "x64 native tools command prompt"), (Folder::Code, "x86 native tools command prompt"), (Folder::Code, "x64_x86 cross tools command prompt"), (Folder::Code, "x86_x64 cross tools command prompt"), (Folder::Code, "node.js command prompt"), (Folder::Code, "install additional tools for node.js"), (Folder::Code, "debuggable package manager")];

/// Addresses of game shops.
const GAME_ADDRESSES: [&str; 6] = ["steam://", "com.epicgames.launcher://", "uplay://", "origin://", "origin2://", "battlenet://"];

/// Where the shops put their games.
const GAME_PLACES: [&str; 14] = [r"\steamapps\common\", r"\epic games\", r"\riot games\", r"\gog games\", r"\gog galaxy\games\", r"\ubisoft game launcher\", r"\ea games\", r"\origin games\", r"\electronic arts\", r"\battle.net\", r"\rockstar games\", r"\xboxgames\", r"\roblox\versions\", r"\.minecraft\"];

/// Folders that their makers keep to one kind of program.
const MAKERS: [(Folder, &str); 7] = [(Folder::Office, r"\microsoft office\"), (Folder::Office, r"\libreoffice\"), (Folder::Code, r"\microsoft visual studio\"), (Folder::Code, r"\jetbrains\"), (Folder::Code, r"\git\"), (Folder::Code, r"\nodejs\"), (Folder::Code, r"\python")];

/// What one program is known by in the file of the settings: its address without the folder of Start, in small letters.
pub fn key(target: &str) -> String {
    target.strip_prefix(r"shell:AppsFolder\").unwrap_or(target).to_lowercase()
}

/// A manual, a link to a page or an uninstaller. It stays in the list and gets no folder.
fn no_program(name: &str, path: &str, windows: &str) -> bool {
    if ["uninstall", "avinstallera", "deinstallieren", "desinstalar"].iter().any(|word| name.starts_with(word)) || path.starts_with("http://") || path.starts_with("https://") {
        return true;
    }
    if path.contains("://") || !path.contains('\\') {
        return false; // an address of a shop, or no file at all
    }
    let file = path.rsplit('\\').next().unwrap_or(path);
    if file.starts_with("unins") || ["setup.exe", "maintenancetool.exe"].contains(&file) {
        return true;
    }
    match file.rsplit_once('.').map(|parts| parts.1) {
        None | Some("exe" | "lnk") => false,
        Some("msc") => !path.starts_with(windows),
        // A dot in the name of a folder is not the end of a file.
        Some(end) => ["html", "htm", "chm", "pdf", "txt", "rtf", "url", "md", "hlp", "mht"].contains(&end),
    }
}

/// `id` is what the folder of Start calls the program, `file` what its shortcut points at (empty for one from the Store), and `windows` the folder of
/// Windows in small letters, with no `\` at its end.
pub fn folder_of(name: &str, id: &str, file: &str, windows: &str) -> Option<Folder> {
    let (name, id, file) = (name.to_lowercase(), id.to_lowercase(), file.to_lowercase());
    let path = if file.is_empty() && id.contains('\\') { &id } else { &file };
    if no_program(&name, path, windows) {
        return None;
    }
    let last = path.rsplit('\\').next().unwrap_or("");
    let package = if file.is_empty() && id.contains('!') { id.split('_').next().unwrap_or("") } else { "" };
    for part in [last, package, &id, &name] {
        if part.is_empty() {
            continue;
        }
        if let Some(found) = KNOWN.iter().find(|(_, keys)| keys.split('|').any(|k| k == part)).or_else(|| BEGINNINGS.iter().find(|(_, start)| part.starts_with(start))) {
            return Some(found.0);
        }
    }
    let games = |folder: &str| ["games", "spel", "spiele", "juegos"].contains(&folder);
    if GAME_ADDRESSES.iter().any(|a| path.starts_with(a) || id.starts_with(a)) || GAME_PLACES.iter().any(|p| path.contains(p)) || path.rsplit('\\').skip(1).any(games) {
        return Some(Folder::Games);
    }
    let family = id.split('!').next().unwrap_or("");
    if path.strip_prefix(windows).is_some_and(|rest| rest.starts_with('\\')) || id.starts_with("microsoft.windows.") || id.starts_with("::{") || id.contains('!') && family.ends_with("_cw5n1h2txyewy") {
        return Some(Folder::Windows);
    }
    MAKERS.iter().find(|(_, folder)| path.contains(folder)).map(|m| m.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_finds_its_folder_without_the_network() {
        let of = |name: &str, id: &str, file: &str| folder_of(name, id, file, r"c:\windows");
        use Folder::*;
        for (name, id, file, wanted) in [
            ("Counter-Strike 2", "steam://rungameid/730", "steam://rungameid/730", Some(Games)),
            ("X", r"D:\SteamLibrary\steamapps\common\X\x.exe", r"D:\SteamLibrary\steamapps\common\X\x.exe", Some(Games)),
            ("Y", r"D:\Spel\Y\y.exe", r"D:\Spel\Y\y.exe", Some(Games)),
            // The table comes before where it lies.
            ("Roblox Studio", r"C:\Users\a\AppData\Local\Roblox\Versions\version-1\RobloxStudioBeta.exe", r"C:\Users\a\AppData\Local\Roblox\Versions\version-1\RobloxStudioBeta.exe", Some(Create)),
            ("Steam", r"{7C5}\Steam\Steam.exe", r"C:\Program Files (x86)\Steam\steam.exe", Some(Games)),
            ("GIMP 3", "GIMP.3", r"C:\Program Files\GIMP 3\bin\gimp-3.0.exe", Some(Create)),
            ("Character Map", r"{1AC}\charmap.exe", r"C:\WINDOWS\system32\charmap.exe", Some(Windows)),
            ("Component Services", r"{1AC}\comexp.msc", r"C:\WINDOWS\system32\comexp.msc", Some(Windows)),
            ("Control Panel", "Microsoft.Windows.ControlPanel", "::{5399E694-6CE5-4D6C-8FCE-1D8870FDCBA0}", Some(Windows)),
            ("Calculator", "Microsoft.WindowsCalculator_8wekyb3d8bbwe!App", "", Some(Windows)),
            ("Get Started", "MicrosoftWindows.Client.CBS_cw5n1h2txyewy!WebExperienceHost", "", Some(Windows)),
            ("Proton VPN", r"{6D8}\Proton\VPN\ProtonVPN.Launcher.exe", r"C:\Program Files\Proton\VPN\ProtonVPN.Launcher.exe", Some(Tools)),
            ("Git GUI", r"{6D8}\Git\cmd\git-gui.exe", r"C:\Program Files\Git\cmd\git-gui.exe", Some(Code)),
            ("Office Language Preferences", "Microsoft.Office.SETLANG.EXE.15", r"C:\Program Files\Microsoft Office\root\Office16\SETLANG.EXE", Some(Office)),
            ("Some Tool", "x", r"C:\Program Files\JetBrains\bin\some.exe", Some(Code)),
            ("Install Additional Tools for Node.js", "x", r"C:\Windows\System32\cmd.exe", Some(Code)),
            ("Unknown", "x", r"C:\Program Files\Unknown\unknown.exe", None),
            ("Some Browser", "x", r"C:\Program Files\x\some.exe", None), // a word in a name is a guess
            // What is no program.
            ("Console RAR manual", r"{6D8}\WinRAR\Rar.txt", r"C:\Program Files\WinRAR\Rar.txt", None),
            ("WinRAR help", r"{6D8}\WinRAR\WinRAR.chm", r"C:\Program Files\WinRAR\WinRAR.chm", None),
            ("Sample UWP Apps", r"{7C5}\Windows Kits\10\Shortcuts\UWPAppsSamples.url", r"C:\Program Files (x86)\Windows Kits\10\Shortcuts\UWPAppsSamples.url", None),
            ("Node.js website", "https://nodejs.org/", "https://nodejs.org/", None),
            ("Steam Support Center", "http://support.steampowered.com/", "http://support.steampowered.com/", None),
            ("Uninstall CMake", "Microsoft.AutoGenerated.{5C1}", r"C:\Windows\SysWOW64\msiexec.exe", None),
            ("Visual Studio Installer", "Microsoft.VisualStudio.Installer", r"C:\Program Files (x86)\Microsoft Visual Studio\Installer\setup.exe", None),
            ("Remove Y", r"D:\Spel\Y\unins000.exe", r"D:\Spel\Y\unins000.exe", None),
            ("A game's rules", r"D:\Spel\Y\rules.pdf", r"D:\Spel\Y\rules.pdf", None),
            ("Own console", "x", r"C:\Tools\own.msc", None),
        ] {
            assert_eq!(of(name, id, file), wanted, "{name}");
        }
        assert_eq!(key(r"shell:AppsFolder\Microsoft.Paint_8!App"), "microsoft.paint_8!app");
        for (_, keys) in KNOWN {
            assert!(keys.split('|').all(|k| k == k.to_lowercase() && !k.is_empty()), "{keys}");
        }
        let mut all: Vec<&str> = KNOWN.iter().flat_map(|k| k.1.split('|')).collect();
        let count = all.len();
        all.sort();
        all.dedup();
        assert_eq!(all.len(), count, "a key stands in two places");
    }
}
