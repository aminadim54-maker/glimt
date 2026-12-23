<img src="visa/icon.png" width="140" alt="The icon of Glimt, a smiling blue shark">

# Glimt

A desktop of its own for Windows 11, written in Rust. Glimt replaces the taskbar with a dock, an island and glass widgets that follow the light of the day.

![Glimt on the wallpaper Black hole](visa/black-hole.jpg)

| | |
|---|---|
| ![The Mac style](visa/mac.jpg) | ![Liquid Glass, with headphones that have just been connected](visa/liquid-glass.jpg) |

## What is in it

- **The dock** with Start, search, your apps, sound and notifications. Drag it to any edge of the screen, or pick a place in the settings. Settings → Dock → Size and position has a line to drag for its size, and shows its shapes as pictures: a dock that floats, or a taskbar from edge to edge like the one in Windows, with Start, search and the apps at the left or in the middle and the buttons at the right. A floating dock can also be made longer under Length, up to the whole edge of the screen: it stays rounded, Start, search and the apps stay together and the buttons go to the far end. Pull an app to another place in the dock and it stays there. Quick settings also switches the keyboard language, like the language button of the Windows taskbar. It always shows, and maximised windows stop at it as they do at the taskbar of Windows. It can also make room for windows or hide until you point at the edge, and show over full screen if you like. There are 28 styles in seven groups, and each is built in its own way and not only coloured: among them islands of glass, bubbles, a taskbar from Windows XP or 95, a glass shelf with reflections, the keys of a keyboard, wood, paper, neon and a terminal. The island, Start, the settings, the menus and the widgets wear the same style, with its colours and corners. Liquid Glass is the dock of the Mac style for the ordinary desktop: a lens that bends the wallpaper and the windows that move behind it, with Start first, then the apps, and the settings, the downloads, the trash and the quick settings at its end. The dock you had comes back with the next style. Shelf, Line and Bubbles leave the space between groups transparent. Slim reserves less space for the dock. The idea came from [Windows 11 Taskbar Styler](https://windhawk.net/mods/windows-11-taskbar-styler). No code from it is used. The icons have six looks (as they are, 3D, glossy, cold, soft or with a shadow) and different movements when you point at them, and you choose which apps the dock shows. Turn the mouse wheel over the dock or the island to change the volume.
- **Mac style:** the switch at the bottom left of the settings turns the whole desktop into a Mac-like one: a menu bar, a dock of glass with File Explorer, a Control Center, and Spotlight on the Windows key. All apps are under Go in the menu bar. Pointers in the same manner come with it, and have a switch of their own under Settings → Display & Pointer. The glass bends and blurs what really lies behind it. Shortcuts in its menus are written with the signs of a Mac keyboard. The screens beside the main one show nothing, not even the taskbar of Windows, so windows can use all of them. A picture of your own can take the place of the icons at the ends of its dock: put files, settings, downloads, trash or trash-full as .png or .ico in the folder `.glimt\icons` in your home folder. Turn the switch off and everything is as it was.
- **Christmas:** Settings → Themes → Christmas puts up the tree, a wreath as the clock and a string of small lamps along the dock. The lamps have a switch of their own under Dock → Icons and hang on every dock style. "Back to mine" takes it all down again. In December a small Santa hat sits on the island and snow lies on the dock, whatever theme you have. Christmas trim in December, also under Dock → Icons, turns that off.
- **The island** at the top with the clock, your music and what Claude or Codex is working on. It opens for a moment when a new song starts or a notification arrives, and stays over games and films, where everything else goes away. Point at it to control the music, click the song for a larger player, and click a notification to open it. Windows opened from it come out of the island: they unfold, fall as a drop, roll down like a blind, zoom or fade, or the whole island grows into the window and a new one pops out. Settings → The island shows each of them moving.
- **A calendar in the island:** click its clock and the month unfolds, with arrows to turn through the others.
- **The shelf in the island:** drag files to the island and they wait there until you drag them on. Glimt only remembers where they are. It never moves or copies them by itself.
- **52 live wallpapers** that fade softly into each other, and each one answers a press on the desktop in its own way: burst a drop of dew or pull a leaf so that it drips, let the striped sun sink, shake the cherry trees, send up fireworks over a pixel city, or bring on the next season by the lake. Among them are a round little shark that swims to and fro in deep blue water and blows bubbles when you click, northern lights over a mountain lake, a black hole, a neon city, cherry blossom by Mount Fuji, fireflies in a glade, a sunrise over misty woods, an eye that follows the pointer, a flower made of letters, glass keys, a rainy road, a tree of dreams, liquid gold, a sword, waves of cut paper, six in large pixels (a garden where the flowers bow to the pointer, a city, the sea, space, a winter night and a waterfall), a misty jungle that clears under your hand, thick oil paint, an autumn valley, a striped retro sun, snowy peaks under the moon, glass orbs behind frosted panes, the real earth from the window of a spaceship, drawn from NASA's maps, and a Christmas tree in the snow whose lamps shine brighter where you point.
- **111 still wallpapers** that Glimt paints in exactly the size of your screen: satin drapes, petals, rays, cold daylight through blinds, soft hills, glass waves, mountains, dunes with sharp crests, planets, paper, still lakes at every time of day, a sea of clouds seen from above, a lake in pixels and more. After that they use no power at all.
- **One place to look through them all:** Settings → Wallpaper → Browse shows every wallpaper at once, with the stills gathered by motif. Point at one to see it large before you choose it, and pick a kind such as nature, space or pixels.
- **A ring of wallpapers on the desktop,** like the weapon wheel of a game: hold the middle mouse button on the empty desktop, point at a kind such as nature, space or pixels, turn the mouse wheel to go through it, and let go. Change wallpaper… in the right-click menu opens the same ring, for a click. Settings → Wallpaper → Changing has four other ways: a filmstrip, a hand of cards, balls of glass, and a tunnel where those you pass fly by. Scroll or use the arrow keys and the desktop changes at once, Enter keeps it and Esc goes back.
- **Wallpapers that change by themselves** every 10 or 30 minutes or every hour, if you want.
- **Your own pictures and videos** as wallpapers, from JPG and PNG to WebP, MP4 and whatever else your Windows can read. Pictures are shown by Windows itself. Videos are played by the graphics card, stand still when nobody can see them and are closed when you play a game. Glimt works on copies and never touches the originals.
- **Sound for every wallpaper**, with its own volume and effects when you click. Off from the start, and only heard while you are at the desktop.
- **Its own desktop mouse:** pulling with the right button marks icons in Glimt's style, and a right click on the empty desktop opens Glimt's menu. The menu of Windows is one click away, and Shift + right click opens it directly. One switch turns all of this off.
- **Quiet ads in Spotify:** Glimt silences an ad in the Spotify app and turns the sound on again with the next song. In Settings → Sound you can also choose to skip them, which starts Spotify again and plays on, or to leave them alone. Right below it, Spotify on the web opens in a window of its own that follows the same choice. It needs Edge or Chrome, and you log in there once. To skip ads in your own browser there is a small extension in the folder [spotify-web](spotify-web): open `chrome://extensions` (or `edge://extensions`), turn on Developer mode, choose Load unpacked and pick the folder. It only sees open.spotify.com. Skipping ads is against Spotify's terms and an account can be closed for it, so it is at your own risk.
- **A large clock** on the desktop in twenty-one styles, and **eleven themes** that change wallpaper, colours, dock, clock, corners and how everything moves with one click. Surprise me mixes one that nobody has seen before. You can always go back to your own. If you want, the dock and the colours follow every new wallpaper, also your own pictures.
- **Your own saved desktops:** save up to nine with names of your choice. Wallpaper, colours, dock, clock and widgets with their places come back with one click. Share one as a small .glimt file, and open one that someone has shared with you.
- **Widgets** for the computer, calendar, focus, notes, music, the load of the last minute, storage, the time in four cities of your choice, the days of the year, a countdown to a day you choose, the moon tonight, your screen time today, the apps that take the most right now (with a button to close them), a sound wave that moves to what plays, soft hills along the lower edge of the screen that move with the sound (they listen to what the computer plays, never to a microphone, and save nothing), your most used apps and your own photos. Drag them where you want and lock them there. A right click picks each one's size, from smallest to largest, and its look: the style's, glass, dark or almost no card. Notes open and save ordinary txt files.
- **Boxes on the desktop** that sort what lies there: apps, folders, files, and pictures with video. Click to open, and the last place of a full box shows the rest in the desktop folder. They follow when files come and go. Together with Settings → Widgets & Desktop → Desktop → Icons on the desktop turned off, the desktop stays tidy. Glimt only reads the desktop folder and never moves anything.
- **An AI buddy:** a little pixel friend that dances while Claude Code or Codex works and says what it does, such as writing code or running commands. It reads only the names of their tools in their own logs, never what was said, and sleeps when nobody works. It lives on the desktop or, small, in a place of its own in the dock: choose under Dock → Icons. From there you can pick it up and throw it, and it leaps home again.
- **The mouse wheel over the dock or the island** changes the volume. One switch turns it off.
- **More to choose:** eighteen colours, clear, normal or dark glass, any size for the dock and the panels, corners like those of the dock, rounder ones or true right angles, the speed of every animation, what shows when an app opens: only its icon, with its name, or on a tile, and how windows fly to and from the dock: poured out of the icon, sucked in like a genie, zoomed or faded.
- **Glass that shows what is behind it:** the dock, the island and the panels show the windows under them, blurred, and not only the wallpaper. The Liquid Glass and Mac styles have it on from the start, and there the dock is a lens that bends what lies behind it. In the other styles it is off, because it takes about 80 MB more memory. The switch is in Settings → Advanced. It rests in games.
- **Settings that are easy to find your way in:** every tab holds what its name says, with what belongs together under one heading. What few people need is under Advanced. There is Undo for the last changes and a button that resets the page.
- **A clock behind the shark:** the last style of the clock, Depth, lies inside the wallpaper. The shark swims in front of the digits, and the mountains of Peaks, The valley, Horizon and Autumn valley hide their feet. On other wallpapers it is an ordinary clock.
- **What's new:** after a larger update a page opens by itself, once, with the big new things and a button to try each of them. It is also in Settings → General.
- **A welcome the first time:** language, dock, style and wallpaper in five short steps. Open it again in Settings → General.
- **Search the settings:** type anywhere in the settings to find a setting, by its name or an everyday word such as transparent, startup or cursor. A click opens the page and marks the row.
- **Night light:** warmer colours in the evening or always, in three strengths.
- **Kind to the battery:** live wallpapers draw half as often on battery and stop behind maximised windows and games.
- **Tells you about a new Glimt:** once a day it asks GitHub which version is the newest and says so in the island. Nothing about you is sent, and it does not ask at all while notifications in the island are off. Click the notice and Glimt fetches the new one, checks that the file is the one GitHub has, and starts again with your settings kept. Settings → General → Update automatically lets Glimt do it without asking, once nobody has touched the computer for three minutes and never during a game. It is off from the start. The check proves that the file is whole and the one on GitHub, not who put it there.
- **Snip:** the screen stands still. Pull a frame or click a window, and the picture is copied when you let go. Choose first if you would rather save it, keep it on top, copy its text or pick a colour, or draw on it with a red pen. It opens from Start, quick settings or a right click on the desktop, and Print Screen opens it too if you turn that on under Settings → Windows. Text is read by Windows' own reader, and nothing leaves the computer. On a screen in HDR the picture can get too bright.
- **Tune each live wallpaper:** its speed, light, colours and a mirrored version.
- **Calls in the island,** like on a phone: while Discord, Teams, Zoom, WhatsApp and other programs for calls use the microphone, or a browser does, the island shows how long the call has been and who is heard. Point at it for a button that turns the microphone off and one that shows the program. That button turns the microphone off for every program, and it is on again when the call ends. Glimt only asks Windows who uses the microphone and how loud it is. It never listens to or records anything.
- **Only Glimt's notices:** one switch hides the boxes of Windows, and the notices come out of the island as a card with the app, the sender and the text. Alarms and calls from Phone Link keep their boxes. Everything comes back when the switch is turned off, and when Glimt quits.
- **See the windows before you click:** rest the pointer on an open app in the dock, and its windows show live above it. Click one to bring it forward, or close it there.
- **Glimt's own Alt+Tab,** off until you turn it on (write alt tab in Start): large live pictures of every window in your style. Click to choose, middle click to close, Esc to cancel. In full-screen games Windows' own stays, and also whenever Glimt does not answer.
- **Quiet in full screen:** while a game or film covers the screen, the island waits with notices and new songs. Afterwards the island tells how many came, and a click shows them. One switch turns it off. The boxes of Windows are hidden by the switch above, or by Do not disturb in Windows.
- **The microphone off with one press:** in the quick settings, in the island's right-click menu, or by writing microphone off in Start. Every microphone is turned off for every program, also one that is plugged in afterwards, and a small red sign stays in the island until it is on again. It stays off through an update, and through a restart or a log-off when Glimt starts with the computer. After a log-off it is on for whoever else uses the computer; after a restart it is still off for them, until they turn it on in Windows. In all other cases Glimt turns on again what it turned off: when you shut down or log off and Glimt does not start with the computer, and when Glimt quits or is ended in the Task Manager. One that is unplugged just then is turned on when Glimt next sees it. With the island hidden, only the red tile in the quick settings tells.
- **Keep the computer awake:** a press in the quick settings keeps the computer and screen from going to sleep for an hour, another until you turn it off, and a third lets them rest again. A small cup in the island shows it. It ends when the time is up, when the computer has been put to sleep anyway and when Glimt quits.
- **Microphone dot:** when a program that is no call listens to the microphone, such as a recorder, the island shows a small orange dot, at first with the program's name.
- **Tools** in one panel beside the dock, opened by the wrench in the dock, from the quick settings in the Liquid Glass style, or by writing tools in Start and choosing Tools: what you have copied, a list of things to do, the timer, the note and how the computer is doing. The first time it opens on the list, after that on the page you used last. Ctrl+Tab goes to the next page, the arrows choose a row and Enter takes it.
  - **To do:** write and press Enter. Press a task to tick it off. The list is kept in `todo.txt` beside the note, one task on each line, so you can also edit it yourself.
  - **System:** the processor, the graphics card, the memory, up to three disks and how long the computer has been on.
- **Clipboard history:** under Tools, or by writing clipboard in Start: the latest texts that you copied, and the last three pictures. Search among the texts, click one to copy it again, or its star to pin it at the top. It is off until you want it, what you copy is only kept in memory, and what a password manager marks as secret is never kept.
- **Widgets on the lock screen:** the calendar, world clock, countdown, moon or year below the clock on Glimt's own lock screen. Win+L shows the lock screen of Windows, where programs cannot put anything.
- **A card for your headphones:** when they connect, two earbuds rise out of their case in the island, or under the menu bar in the Mac style, with a ring around each that fills to its battery. A button disconnects them, and a line in the island says when they leave. Large headphones and loudspeakers have drawings of their own. Headphones that only tell Windows one level get one ring for both, and the level of the case is not shown, because Windows does not know it. Everything else with Bluetooth shows its name and its battery.
- **Nine ways for icons to move,** chosen in a list with an icon that shows each one.
- **Six ways for the dock to answer a click,** chosen in Settings → Animations with a picture that shows each one: a drop of glass, a neon glow, a bounce, a ripple, a light that follows the pointer, or the icon lifting while its neighbours step aside.
- **Put an app in the dock** by right-clicking it in Start.
- **Apps come and go softly:** one that leaves the dock shrinks and goes up in a small puff while the others slide together, and a new one grows in and pushes them apart.
- **Folders in Start:** the programs sort themselves into folders, such as Games, Office, Web and chat, and Music and film, above the list from A to Z. Click a folder to open it. Drag a program onto a folder to move it there, or right-click it and choose Move to folder; Let it sort itself takes the move back. For a folder of your own, drop one program on another or choose New folder, and give it a name; right-click it to rename or remove it. A folder shows from three programs, or from one that you put there, so a computer with only a few programs shows no folders. Settings → Windows → Start shows: only the list, if you like.
- **Start from A to Z:** all apps in order with a letter for each group, and the letters at the side take you straight to one. The settings and the power button are beside the search field. A misspelt name finds the app all the same. It is the apps that Windows has in its own Start, without the manuals, links and uninstallers beside them. The tools of Windows lie in the folder with its name, or among the others when Start has no folders, and are found by theirs, after the apps. Below what it finds stand a search among your files and one on the web. Spotlight in the Mac style has only apps and settings.
- **Commands in Start:** write dark, night light, lock, timer 10, volume 40, next song, the name of a theme and more. Write ? to see them all.
- **Modes:** save mode work keeps the open programs and the volume. Write work to open them again.
- **A window on top:** right-click an open app in the dock for a small live picture of its window. The wheel zooms in, and double click brings the window forward.
- **The wheel between windows:** over an app with several windows showing, it steps through them.
- **Start finds Windows' own settings:** type settings, Bluetooth or display and the right page in Windows opens. Type a sum such as 12*8 and click the answer to copy it.
- **Half the screen each:** right-click an open app in the dock and choose the left or the right half. Glimt then asks which open app goes on the other half.
- **Timer in the island:** right-click the island, or open Timer under Tools, for a timer of 5, 15 or 25 minutes, or a pomodoro of 25 minutes work and 5 minutes break. The island counts down instead of showing the clock and says when time is up.
- **Recycle bin in the dock:** at the far end, with a dot when something is in it. Right-click to empty it, Windows asks first.
- **Closing for real:** Close in the dock ends the whole program with everything it started, also the ones that hide in the corner by the clock, such as Steam. A program that asks about unsaved work is left alone.
- **Programs are their own:** what you start from the dock or Start is started by Windows Explorer, so the Task Manager never counts it as part of Glimt.
- **Seven ways for the dock to hide** and come back: it folds up, sinks in a wave, is pulled into the edge, hops, crumbles, slides or fades. They are in Settings → Animations, with a moving picture of each.
- **The volume keys** show a bar in the island instead of Windows' box, and so do the buttons on a headset. In the Mac style the bar hangs under the menu bar.
- **Choose where the sound comes out** in the sound panel, when there is more than one device. Calls keep the one they have.
- **A loudspeaker for each program:** click a program's name in the sound panel to choose where just that one is heard, such as music in the speakers while a game is in the headset. Windows remembers it, as if it were chosen in its own volume mixer. Some programs only move when they are started again, and those with a device chosen in their own settings stay there. A program that was moved no longer follows the volume of All sound.
- **Bluetooth and networks** without Windows' settings: connect, disconnect, pair something new, remove it, join a network and forget it. All of Windows' settings are one click away.
- **Quick settings** in one panel: Wi-Fi and Bluetooth, the song, the volume, the brightness of the screen, night light, a snip and text from the screen, the keyboard language, the microphone, keep awake, and lock, sleep, restart and shut down. The brightness only shows on screens that let the computer change it. There is also a panel for the sound of each program, and the icons of programs in the background.
- **If you want:** music in the dock in the colour of the cover, the load of the computer in the island when something covers the screen, and windows that share the screen by themselves. Windows can also be thrown, which is off from the start: let go of one while your hand is still moving and it glides on and stops softly, at the latest at the edge of the screen. Turn it on in Settings → Windows.
- **Four languages:** English, Swedish, German and Spanish. Change it in Settings → General.
- **Your own window theme, app icons and lock screen.**
- **Clean up Windows** (write clean up or debloat in Start): preinstalled apps, adverts, tracking, AI, programs that start with Windows and old files in one panel. Nothing is ticked and nothing happens before you have said yes to a list of it. Settings and start-up programs can be put back under Cleaned; many apps cannot be fetched again, and deleted files are gone, which is said first. It never touches Defender, the firewall or Windows Update, and no part of Glimt's cleaner runs as administrator; only hibernation, which Windows' own program turns off, makes Windows ask. If you throw away Glimt.exe without "Remove Glimt", what was changed stays in Windows.

## Pictures

| | |
|---|---|
| ![The dream tree](visa/dream-tree.jpg) | ![Glass keys](visa/glass-keys.jpg) |
| ![Sakura](visa/sakura.jpg) | ![The planet](visa/planet.jpg) |
| ![City from above](visa/city.jpg) | ![The sword](visa/sword.jpg) |
| ![Neon city](visa/neon.jpg) | ![Fireflies](visa/glade.jpg) |
| ![Northern lights](visa/aurora.jpg) | ![Misty forest](visa/forest.jpg) |
| ![The eye](visa/eye.jpg) | ![The flower](visa/flower.jpg) |
| ![Summer meadow](visa/meadow.jpg) | ![Clocks in the settings](visa/clocks.jpg) |
| ![The first page of the settings](visa/settings.jpg) | ![All wallpapers in the settings](visa/backgrounds.jpg) |
| ![The dock styles](visa/styles.jpg) | ![The earth from a spaceship](visa/earth.jpg) |

## Get started

1. Download `Glimt.exe` from [Releases](../../releases/latest) and put it in a folder of its own.
2. Start it. The file is not signed, so Windows may warn you the first time. If you would rather not trust it, build it yourself as described below.
3. **Alt + Space** opens Start, but never while a game fills the screen. Right-click the dock for the settings.

To stop using it: Settings → General → Remove Glimt. What Glimt has changed in Windows is then put back, except apps and files that were removed with Clean up Windows, and hibernation that was turned off.

## Good to know

- Glimt is a hobby project and has only been tried on one computer with Windows 11. The dock and the wallpaper are shown on the main screen.
- On an N edition of Windows 11, install Microsoft's Media Feature Pack first. From 0.12.1 only films as wallpapers need it.
- The Windows key opens Glimt's Start, also on top of games, but not while a program that runs as administrator is in front. For this Glimt listens to the keyboard, only to see whether the Windows key is pressed on its own, and Print Screen if you gave it to the snip. Nothing is saved, and you can turn it off in Settings → General.
- For the desktop mouse Glimt listens to the mouse, only to see clicks and pulls on the empty desktop. Nothing is saved, it stops while something fills the screen, and you can turn it off in Settings → Widgets & Desktop → Desktop.
- If Glimt crashes or stops answering, a small helper brings the taskbar of Windows back and starts Glimt again.
- Wi-Fi passwords that you write in the panel go straight to Windows and are not saved by Glimt.
- Where the glass shows windows, as it does in the Liquid Glass and Mac styles until you turn it off in Settings → Advanced, Glimt looks at the windows that lie behind it, only while they do: a few times a second, and for the dock that is a lens each time something moves there. The pictures live in memory for a moment. Nothing is saved or sent, and programs that do not let themselves be captured are left out.
- Signing in is always done by Windows itself.
- Before an app is pinned to the dock its signature is checked. That does not replace an antivirus program.
- The Light trail remembers which programs you have used during the day. It is only saved on your computer, in the folder `.glimt` in your home folder, together with when and how often apps have been used, for the widget with your most used apps. Nothing of this is saved while the Light trail is paused. When you open the source of a song, Glimt reads the names of the browser's tabs to find the right one. Notifications are only read to be shown in the island and are not saved. Texts and pictures that you copy are only kept, in memory, if you turn on the clipboard history, and they are gone when Glimt ends. Of the shelf only the paths of the files are saved. Glimt does not send any of this anywhere. If you choose Search the web, Google opens in your browser.

## Build it yourself

You need [Rust](https://rustup.rs) and Microsoft's C++ build tools.

```powershell
cargo build --release
cargo test
```

The program ends up in `target\release\glimt.exe`. The tests also draw pictures of every part (`glimt-*.png`), so that you can see what a change looks like. One of them clicks, pulls and types at random on a desktop that nobody sees.

## Ideas and changes

Open an [issue](../../issues) if you have an idea or have found a bug. To change something yourself:

1. Fork the repository and make a new branch.
2. Make the change and run `cargo test`.
3. Open a pull request and say what it does. A picture helps if it can be seen.

By sending a pull request you agree that your change is shared under the same licence as the rest. Swedish and English are both fine.

## Licence

[PolyForm Noncommercial 1.0.0](LICENSE.md). You may use, change and share Glimt privately and for other noncommercial purposes. You may not sell it or use it in a company.

The maps of the earth, the moon and Mars in `bilder/` are made from pictures by NASA (Blue Marble, Black Marble, Visible Earth, LROC and the Mars map of its 3D resources), which are free to use. NASA has nothing to do with Glimt.

Glimt is not made or approved by Microsoft. Windows, its logos and the names and icons of other programs belong to their owners. What Glimt is built with, and whose it is, stands in [THIRD-PARTY.txt](THIRD-PARTY.txt), and from 0.12.1 in Glimt too: write licences in Start.
