<p align="center">
  <img src="crates/mothdmx/assets/art/logo.png" width="128" alt="MothDMX logo">
</p>

<h1 align="center">MothDMX</h1>

<p align="center">
  <b>Light up your room to the music. No lighting desk, no programming, no manual.</b><br>
  Free, open source DMX lighting software for hobbyists, home DJs and small venues, written in Rust.
</p>

<p align="center">
  <a href="LICENSE"><img alt="MIT licence" src="https://img.shields.io/badge/licence-MIT-blue"></a>
  <img alt="Written in Rust" src="https://img.shields.io/badge/made%20with-Rust-orange">
  <img alt="Windows and Linux" src="https://img.shields.io/badge/runs%20on-Windows%20%7C%20Linux-informational">
  <img alt="Art-Net, sACN, Enttec" src="https://img.shields.io/badge/DMX-Art--Net%20%7C%20sACN%20%7C%20Enttec-purple">
</p>

## How to use it (Windows)

Nothing to install and nothing to compile: the Windows program is ready to run.

1. **Download** the latest Windows build from [Releases](https://github.com/MothDMX/mothdmx/releases/latest) and unzip
   it into a folder (a new `MothDMX` folder on your desktop is fine): `mothdmx.exe` needs `libunwind.dll` next to it.
2. **Double-click `mothdmx.exe`.** The program isn't signed, so Windows may say *Windows protected your PC*: click
   **More info → Run anyway**. If the firewall asks, allow private networks so your phone can be the remote.
3. **Try it without lights**: **File → Load demo rig**, open the **Auto DJ**, press **Start Auto DJ** and play music on
   the computer (Spotify, YouTube, anything). **Show on a big screen** shows the show in 3D.
4. **Your own lights**: plug in your DMX interface (don't have one? see [DMX hardware](#dmx-hardware)) and pick it in
   **Setup → DMX interface…**. Then **Add lights**: choose your light, how many and the first DMX address, and set
   the same address on the light itself. Light not in the list? **Make a fixture** walks you through it. The
   [quick start](#quick-start-a-few-lights-and-an-open-dmx-cable) below takes you from the box to a show.
5. **Phone remote**: the **Phone remote** button shows a QR code; scan it with a phone on the same Wi-Fi.

No fixture files come with MothDMX: it reads them from a `Fixtures` folder next to `mothdmx.exe`, or a FreeStyler-style
library installed in `C:\FreeStyler\Fixtures`. On Linux, [build it from source](#building-from-source).

<p align="center">
  <img src="docs/images/lights-moving.webp" alt="Animation: a 3D room where six hanging moving heads sweep coloured beams with gobos across the dance floor while wall lights chase colours, during the look called Vortex">
  <br><sub>The Auto DJ playing a party, seen in 3D: every beam you see is what your real lights are doing right now.</sub>
</p>

---

Press **Start** on the Auto DJ, put some music on, and every light you own (moving heads, LED PARs, lasers, the fog
machine) plays a show made for that song: on the beat, big on the drop, calm when someone talks, a soft glow when the
music stops. Watch it in 3D on a TV, run it from your phone, or take the controls yourself with picture buttons and
plain words.

MothDMX is **FreeStyler-inspired** and **partly compatible with FreeStyler**: it reads FreeStyler-style `.fxt` fixture
files and speaks the FreeStyler-style TCP and SendMessage remote protocols, so many existing fixture files and remote
apps keep working.

## Contents

- [How to use it (Windows)](#how-to-use-it-windows)
- [Highlights](#highlights)
- [Quick start: a few lights and an Open DMX cable](#quick-start-a-few-lights-and-an-open-dmx-cable)
- [The Auto DJ](#the-auto-dj)
- [The big screen: your show in 3D](#the-big-screen-your-show-in-3d)
- [The web remote](#the-web-remote)
- [Everything else](#everything-else)
- [Getting started](#getting-started)
- [DMX hardware](#dmx-hardware)
- [Remote control and APIs](#remote-control-and-apis)
- [AI: what it adds, setting it up, privacy](#ai-and-privacy)
- [Building from source](#building-from-source)
- [For developers](#for-developers)
- [Licence](#licence)

## Highlights

| | |
|---|---|
| 🎧 **Auto DJ** | A built-in lighting jockey. It listens to whatever plays on your computer (Spotify, YouTube, any app) or a microphone, finds the beat, hears build-ups, breakdowns and drops, and designs a new look every phrase for the lights in *your* room. |
| 📺 **Big screen 3D viewer** | A full-screen 3D view of your room with a moving camera, beams, gobos and the music's timeline. On the computer, or in any browser on a TV. |
| 📱 **Web remote** | Open it on any phone or tablet on your Wi-Fi: Auto DJ, Super Overrides, every fixture, scenes, buttons, master. Built into the program, works without internet. |
| ⚡ **Super Overrides** | Take over every light at once, whatever is playing: blackout, strobe in step, one colour, colour patterns, heads dancing. **Release all** goes back to the show. |
| 🧊 **3D stage** | Build your room (sloping roofs and skylights too, tables, sofas, doors, a TV, a DJ booth, speakers, pillars), place your lights, aim heads by dragging on the walls and floor. |
| 🎛️ **One control panel** | Brightness, colour, effects, movement, beam, gobos and programs for whatever lights you pick, with greyed-out controls that tell you why. |
| 🎬 **Shows** | Drag scenes onto tracks like in music software: fades, speed, repeats, snap to the beat. |
| 🧙 **Fixture Creator** | Light not in the library? A step-by-step wizard (with an optional AI helper) tests each channel with you and builds the fixture. |
| 🤖 **AI, if you want it** | With your own key (or a model on your own computer) the AI plans the lights for each song, designs looks for your room, makes a party theme from a few words and helps you add a light from its manual. Everything works without it. [More](#ai-and-privacy). |
| 🌗 **Light, dark and show mode** | Show mode turns the whole window dim red, so it doesn't spoil your eyes (or the room) in the dark. |

## Quick start: a few lights and an Open DMX cable

The smallest rig that makes a real show: a computer, one USB DMX cable and a few lights. Here it is with four LED PARs;
moving heads, lasers and fog machines are added the same way. About 15 minutes.

**What you need**

- A Windows computer with [MothDMX](#how-to-use-it-windows) on it.
- An **Enttec Open DMX USB** (or another FT232R USB DMX cable). Its DMX end is 5-pin, most lights are 3-pin, so add a
  **5-pin to 3-pin adapter** (5-pin male to 3-pin female). More in [DMX hardware](#dmx-hardware).
- Your lights, and one **3-pin DMX cable** per light.

**1. Plug it together**

DMX is one line that goes from light to light:

```text
computer ── USB ── Open DMX ── adapter ── DMX IN [light 1] DMX OUT ── DMX IN [light 2] DMX OUT ── ... [light 4]
```

Always from a light's **DMX OUT** to the next light's **DMX IN**. The last light's DMX OUT stays empty.

**2. Tell MothDMX about the cable**

Plug the Open DMX into a USB port (Windows installs its FTDI driver by itself the first time) and pick **Setup → DMX
interface… → Enttec Open DMX USB**. The top of the window shows the DMX output and whether it is sending. If MothDMX
says `ftd2xx.dll` isn't available, install FTDI's D2XX driver from [ftdichip.com](https://ftdichip.com/drivers/d2xx-drivers/)
and plug the cable in again.

**3. Add your lights**

Click **Add lights**, type the brand or model ("par", "spot", "Stairville"), pick your light and say how many you
have. Leave **Pick free DMX addresses for me** on: every light gets its own channels, and MothDMX tells you what to set
on each one. Four 8-channel PARs come out like this:

| Light | Set its DMX address to | It uses channels |
|---|---|---|
| PAR 1 | 1 | 1-8 |
| PAR 2 | 9 | 9-16 |
| PAR 3 | 17 | 17-24 |
| PAR 4 | 25 | 25-32 |

On the light, press **MENU** until the display shows `A001` or `d001` and change the number (older lights have DIP
switches: MothDMX draws how to set them). If the light has more than one channel mode, set the one you picked (here
8 channels).

*Not in the list?* **Make a fixture** asks what each channel does, straight from the light's manual, and tests it with
you. It takes a few minutes, and with [AI set up](#ai-and-privacy) the helper reads the channel chart for you.

**4. Check that it works**

On the **Lights** screen click a light, then **Full** or a colour in the Fixture control panel on the right. The real
light should follow. If it doesn't:

- Is the cable in the light's DMX **IN**, and does the top of the window say the DMX output is sending?
- Does the address on the light match the one in MothDMX, and is it in the same channel mode?
- Is the light in DMX mode? Many cheap lights start in sound or auto mode until they see DMX, some need it set in the
  menu.
- Two lights doing the same thing have the same address: give each its own.

The phone remote's **Output** page shows every DMX channel as it is sent, so you can see what a light is being told:

<p align="center">
  <img src="docs/images/dmx-output.gif" width="760" alt="Animation of the web remote's Output page: a grid of DMX channels 1 to 112 whose values change live while a show plays">
  <br><sub>Live DMX: eight channels per moving head (shutter, dimmer, colour, gobo, pan and tilt), four per wash.</sub>
</p>

**5. Show MothDMX your room**

Open the **3D stage** and drag each light to where it really is, left to right. That's all PARs need. For moving heads
also say whether each one hangs or stands, and which way it faces: the Auto DJ then aims them at your dance floor
and walls instead of guessing. A head close to a wall? Tell it so, and it never shines at that wall: see
[Where moving heads may point](#where-moving-heads-may-point).

**6. Press Start**

Open the **Auto DJ**, press **Start Auto DJ** and play music on the computer. That's the show: on the beat, bigger on
the drop, calm when the music stops. **Love it** / **Not this one** teach it your taste, **Phone remote** puts the
controls on your phone, and **Show on a big screen** shows it in 3D on a TV.

## The Auto DJ

<p align="center">
  <img src="docs/images/autodj.jpg" alt="The Auto DJ screen: Stop button, what it hears, the look playing with its colours, the last minute of music and every light's colour over time">
</p>

One button. The Auto DJ listens and plays every light you have, the way a lighting jockey would.

**It listens like a DJ**
- Hears **this computer's own sound** (no microphone needed, whatever app plays it) or a **microphone** for music on a
  phone or speaker. *Automatic* listens to both and follows the one with music.
- Finds the **tempo** and lands on the **beat**: beats are predicted ahead and locked onto the kick, not the hi-hats.
- Hears how big the music is, **build-ups**, **breakdowns** and **drops** (within about 20 ms of the first kick).
- Tells **music from talking**: when the DJ or your friends talk, it goes calm and warm. When the music stops, a soft
  glow, dim light or dark (your choice).

**It designs looks like a lighting jockey**
- Every look is built from parts: where the heads point, how they move (circles, sweeps, figure eights, fly-outs,
  pendulums, spirals, rain...), brightness patterns over heads and wall lights in different orders, and a colour
  scheme. **119 built-in looks** and **5 moments** (crowd blinders, fireworks, lightning, blackout hit, wall wash) to
  play by hand too.
- **A new look every phrase**, never repeating itself, with new colours from about 40 hand-made palettes or colour
  harmonies.
- **The drop**: a build-up closes in, *Get ready* takes the room dark down to one white beam for the last two bars,
  then a white flash (strobe only if you allow it) and a big new look.
- **Always moving**: while there's sound the room never sits still: slow figure eights, rolling colours, gobos that
  change.
- Uses everything your lights have: gobos (shaking, turning), prisms, zoom, frost, iris, split colour-wheel slots,
  white / amber / UV LEDs mixed into the colour, lasers, and fog, haze, foam, snow or bubble machines on the big
  moments.

<p align="center">
  <img src="docs/images/autodj-drop.webp" alt="Animation of the big screen through a drop: the build-up closes in, Get ready leaves one white beam in a dark room, the room flashes white on the drop, then a new look starts">
  <br><sub>Ten seconds of a song: build-up, <i>Get ready</i>, the drop, and the new look after it. (Strobe is off here; the drop can strobe if you allow it.)</sub>
</p>

**Party themes**
- Pick a theme and the whole show keeps to it while it still follows the music: **Halloween** (flickering lights,
  creeping beams, lightning, pumpkin orange and poison green), **Christmas** (fairy lights, snowfall, candy canes),
  winter, spring, summer, autumn, Valentine's, New Year's Eve, Easter, a birthday, disco, tropical, outer space and
  Bonfire night. The one coming up is first ("Halloween in 12 days").
- Every theme has **looks of its own**: a spider's web and jack-o'-lanterns, the star of the north, snowflakes and a
  blizzard, blossom and bunny hops, a beach ball bounced round the room, a hula and a volcano, falling leaves, a love
  heart and Cupid's arrows, a New Year countdown and champagne, balloons popping and "make a wish", the disco point and
  a light-up floor, planets orbiting and warp speed, a Catherine wheel and fireworks. Each is made for the lights you
  have: shapes are drawn where your heads reach, candles and embers need lights that dim, glitter and confetti want
  colour-mixing LEDs, a room with only PARs gets the colour and flash looks.
- A theme sets the **colours** (the only ones the lights use), the **gobos** (none, some or lots, the stars, spirals or
  snowflakes first), the **looks** that suit it and how often each **moment** comes. Change any of it and keep it as
  your own theme.
- **Describe your party** in a few words ("a spooky graveyard with green fog", "Ibiza sunset", "a unicorn birthday") and
  the AI makes a theme for it, with a few looks of its own.

**It knows your room**
- Lights are placed in the 3D stage, so moving heads are **aimed at real places**: hanging heads at the dance floor and
  the front wall (never the wall right behind them), heads on the floor or a table at the ceiling, PARs washing the walls.
- It works out what each head can actually reach and makes far-away heads swing as far as the near ones.

**It learns what you like**
- **Love it** / **Not this one**: your votes shape every choice after that (per location).
- **Song memory**: love a look during a song, and it comes back at the same moment next time that song plays.
- **Kept moments**: click a great moment on the timeline and save it as a scene (or put it on a button). Tap it later and
  the Auto DJ plays it over its own show for a phrase.
- It **learns a song's shape** by listening (intro, build, drop, breakdown) and meets the drop on time when it plays
  again.

**With AI (optional, your own key)**
- Reads what's playing (Windows media controls: Spotify, browsers, BBC Sounds...) or a song you type, and asks the AI,
  **from the song's name only**, to design a light plan: palettes for its quiet parts, groove and peaks, its structure
  and 6-8 looks made for it.
- **Fresh looks live** every few minutes for what is playing now, and **looks designed for your room** from the lights
  you have and where they are.
- **Recognises songs from the sound** (off by default) through AudD or speech-to-text, for music from a microphone or a
  DJ mix.
- **AI at work** shows every call: what was sent, tokens, time and cost.

You can also tap the beat, halve or double the speed, pick a style (Party, Club, Chilled, song by song), how wild,
how much strobe, whose colours, and what each light does.

## The big screen: your show in 3D

<p align="center">
  <img src="docs/images/bigscreen-web.jpg" alt="The Auto DJ on the big screen: a 3D room with moving-head beams, the tempo, what it hears and the last minute of music">
</p>

<p align="center">
  <img src="docs/images/bigscreen-cameras.jpg" alt="Four views of the same show: from the back, from the dance floor, from the side and from above">
</p>

Put the Auto DJ on a TV or a wall. The big screen films your room like a music video: the camera **glides between
views, pushes in on the beat and cuts close on the drop**. Around it: the look playing and its colours, the tempo and
energy dial, lows / mids / highs, the song's parts, what the AI is doing, and the last minute of music with every
light's colour under it.

- **On the computer**: *Show on a big screen* on the Auto DJ screen (or the Window menu) goes full screen; the arrow
  keys change the view, Esc leaves.
- **In a browser**: open `http://<computer>:8080/bigscreen` on a smart TV, a laptop by the decks or a projector. It is
  a real 3D scene (three.js, served by MothDMX itself, no internet needed) with bloom on the beams. It adapts to the
  device: *Auto* steps down from High to Medium, Low and a flat 2D plan when frames drop. Several screens can watch at
  once, each with its own camera.
- **Touch controls**: on a touchscreen the browser big screen has picture buttons down its right side (elsewhere:
  *Touch controls*, or press C): **Blackout**, **Strobe** (tap to switch it on, hold to flash), **Colour**, **All on**,
  **Fade out**, **Patterns**, **Heads** and **Fog** over every light, whatever plays, **New look** for the Auto DJ and
  **Let go** to hand the lights back. Patterns started while the Auto DJ plays keep to the music's beat.

<p align="center">
  <img src="docs/images/bigscreen-desktop.jpg" alt="The desktop big screen cutting close on a moving head during the Fireworks look">
  <br><sub>The desktop big screen cutting in close during the <i>Fireworks</i> look.</sub>
</p>

Every light is drawn as what it is (a head in its yoke, a scanner, a PAR can, an LED bar, a laser fan, a fog machine
puffing), turning at real motor speed, with its gobo projected where the beam lands.

## The web remote

<p align="center">
  <img src="docs/images/web-remote-phones.png" alt="The web remote on a phone: Auto DJ, Super Overrides, Fixtures, Live and Override buttons">
</p>

MothDMX runs its own web server. Open `http://<computer-ip>:8080` on any phone, tablet or laptop on the same network
(the **Phone remote** button shows the address and a QR code). Nothing to install, nothing in the cloud.

- **Auto DJ**: start / stop, what it hears, Love it / Not this one, Change it up, tap the beat, speed, party themes
  (and making one with the AI), style, strobe, machines, colours, kept moments, effects, what each light does, and a
  link to the big screen.
- **Super**: the Super Overrides, big buttons made for a thumb.
- **Fixtures**: every light as a tile in its live colour, colour picker, pan / tilt pad, wheels, programs, every channel.
- **Live, Cue, Buttons, Submasters, Output** (live DMX levels) and an **API** page.
- **Setup**: locations, adding lights, the DMX interface, shared setups, and **Update**: see what's new and update the
  computer by the decks from your phone (it asks about unsaved changes first, then comes back by itself).
- Dark by default with a light theme; keyboard shortcuts (`B` blackout, `Space` GO); an optional **PIN**.

<p align="center">
  <img src="docs/images/web-remote-autodj.jpg" width="640" alt="The web remote's Auto DJ page in a desktop browser">
</p>

## Everything else

### Lights and the Fixture control panel

<p align="center">
  <img src="docs/images/lights-and-control.jpg" alt="The Lights screen with four heads picked and the Fixture control panel showing quick picks, brightness, strobe, colour and colour wheel">
</p>

Every light is a card glowing in its live colour. Click to pick, drag to arrange. The **Fixture control** panel shows
everything the picked lights can do, with one-click **quick picks** (off, full, strobe, colours, gobos, point up,
circle, fog). Controls a light can't do are greyed out and say why. **Save this look** records scenes step by step.

### 3D stage

<p align="center">
  <img src="docs/images/stage-3d.jpg" width="720" alt="The 3D stage window: a room with hanging heads projecting gobos, floor heads and wall washers">
</p>

Type in your room's size, add raised ceilings and sloping roofs, place your lights, say which way they hang and which
wall they're up against. **Drag on the room to aim** the picked heads there. The Auto DJ uses all of it.

**Room objects** build up the rest of the room: add a table, the DJ booth, speakers, a stage riser, a box, a round table,
a pillar, a ball, a sofa, a corner sofa (stretch either side), bar stools, single, double or triple doors (wooden or glass) and windows, a TV (on
its stand or on the wall) and **speakers** (a PA speaker, a speaker on a pole, subwoofers, a column speaker, hi-fi
speakers and studio monitors: their cones fill the front whatever size you make them; stand a speaker on a pole on a
sub and its pole goes into it), **plants** (a dragon tree, a snake plant, and a spider plant and a cactus small
enough for a window sill) and **kitchen things** (a UK-style sink with a drainer and mixer tap, an induction hob: they go
on top of kitchen units or a box), **home** things (a fridge freezer, a bookcase, a sideboard, an armchair, a coffee
table, a floor lamp, a rug), **club and bar** things (a bar counter with a foot rail, a back bar of bottles, a DJ booth
with decks, poser tables, truss, a mirror ball) and **air conditioning** (on a wall, or in the ceiling), drag it to where it really is and drag its dots to size it. Doors, windows and wall TVs stay flat on
a wall, nothing ever leaves the room, lights stand on top of things (and go with them when you move them), beams land on
them, and the big screen shows them too.

### Shows

<p align="center">
  <img src="docs/images/shows.jpg" alt="The Shows timeline: tracks of scene clips with fades, tempo and snap to beat">
</p>

Put scenes on tracks like in music software: higher tracks play over lower ones, clips fade in and out, repeat, change
speed and snap to the beat. Several shows can play at once.

### Moves

<p align="center">
  <img src="docs/images/moves.jpg" alt="The Moves screen: a gallery of 25 movement patterns, a pad to draw your own and shape settings">
</p>

25 movement patterns (or draw your own), spread over your heads, mirrored, stretched and turned, then saved as a
scene. **Keep-out areas** make sure a head never points somewhere it shouldn't (a window, a mirror, people's eyes),
whatever is playing.

### Where moving heads may point

A moving head can turn almost all the way round, and by itself it doesn't know there's a wall 30 cm behind it, a window
beside it or a sofa full of people under it. Tell MothDMX once and **nothing** points there again: not the Auto DJ, a
scene, a show, a button or your own hand on the controls. The head stops at the edge and turns back.

<p align="center">
  <img src="docs/images/heads-by-a-wall.webp" alt="Animation, two views of the same sweep by two hanging heads at the back wall. Left, standing free: the beams run up the wall behind them. Right, set as up against the back wall: the beams stop under the heads and go back out over the floor">
  <br><sub>The same front-to-back sweep twice. Left: the heads don't know about the wall. Right: <i>up against the back wall</i>.</sub>
</p>

**A head by a wall** (the usual case: heads on a bar or a shelf along one side of the room)

- **3D stage**: right-click the head and choose **Up against the back wall** (or left, right, front; the nearest wall is
  first in the list). *Stands free* takes it off again.
- **Phone remote → Room**: tap the heads, then the wall under *Up against a wall (it never shines at it)*.

<p align="center">
  <img src="docs/images/room-walls.png" width="760" alt="The web remote's Room screen: the room from above with two heads picked at the back wall, and the buttons back wall, left wall, right wall, front wall with back wall switched on">
  <br><sub>The Room screen on the web remote: two heads picked, <i>back wall</i> switched on.</sub>
</p>

A head in a corner can be up against two walls. The Auto DJ reads the same setting when it designs looks: a head by
the back wall plays to the dance floor and the wall opposite, a head that stands free shines all round. The Move card
of the Fixture control panel shows the walls a head is up against, and its pad shows the part it can't reach in red.

**Anywhere else it must not point** (a window, a mirror, the neighbours, people's eyes at the bar)

On the **Moves** tab, pick the heads, press **Keep-out areas**, hold the mouse down and draw round the area on the
pad. Draw as many as you like; each head keeps its own. The 3D stage shades a picked head's areas on the walls and
floor, so you can see what you fenced off.

**So that "left" really is left**

These only work when MothDMX knows which way each head faces. Do it once per head:

- **Line up my heads** (phone remote → Room) lights one head at a time and asks you to point it at the front wall, the
  back wall and the right wall. From that it works out the head's front, whether it's mirrored and how far it turns.
- Or by hand on the Move card of the Fixture control panel: **On the floor** / **Hanging**, drag the dot until the
  head points at the front wall and press **This is the front**, then **Swap left ↔ right** if it goes the wrong way.
- A head that turns less than the usual 540° / 270°: Move card → **How far it moves → Check…**.

### Super Overrides

<p align="center">
  <img src="docs/images/super-overrides.jpg" alt="The Super Overrides screen: blackout, all on, strobe, hold to strobe, fade out, colours, light patterns and moving heads dancing">
</p>

Nothing to program: tap and every light does it, over whatever plays. Blackout, all on, a strobe that keeps every light
in step, fade out and back, one colour for all (or the nearest colour-wheel slot), moving colours, light patterns
(chase, wave, can-can...) and heads dancing, all at one tempo you can tap.

### And more

- **Touch mode**: one big page for a touchscreen by the decks: your set of scenes and buttons, upright faders, Tap,
  Blackout, Stop all. Comes on by itself on a touchscreen.
- **Fixture Creator**: a wizard for moving heads and LED PARs. *I have the channel list* or *help me find out* (it tests
  one channel at a time and you say what the light did). It tells you what to set on the fixture itself ("Set the
  fixture's DMX address to 1"), has live test faders, and an optional **AI helper** that can read a channel chart and
  fill in the whole fixture with you. Gobo pictures can be made with AI too.
- **Override buttons** (6 pages of 30), a **cue** of 20 scenes playing at once, **cuelists**, **20 submasters**,
  groups, master, speed, tap, freeze, fog.
- **Your work is safe**: changes are never dropped silently, every save checks the file and keeps a backup, and where
  your lights are in the room saves itself.
- **Pick your screen**: open on the monitor you choose, at 1080p and up, with Windows display scaling.
- **Share my setup** (File menu): save your lights, your room and your looks as one `.mothsetup` file for a friend or
  the [Discord](https://discord.gg/JQ5aVcgQ). They drag it onto MothDMX and it opens as a new location, with the
  fixtures you made in the Fixture Creator and your gobo pictures. AI keys, your DMX interface, ports, phone remote PIN
  and microphone never go in.
- **Updates itself** (Update menu): it looks for a new version when it starts and every few hours, shows what's new,
  and *Update now* fetches it, keeps the copy you had as `mothdmx-previous.exe` and starts again on the same location.
  Nothing changes until you choose to, here or from the phone remote. A copy built from a private fork updates from it
  with a read-only GitHub token, kept encrypted on that computer.

<p align="center">
  <img src="docs/images/fixture-creator.jpg" width="720" alt="The Fixture Creator's first step: Moving Head or LED PAR, with the AI helper button">
</p>

## Getting started

### Windows

See [How to use it](#how-to-use-it-windows) at the top: download `mothdmx.exe` and `libunwind.dll` from
[Releases](https://github.com/MothDMX/mothdmx/releases/latest) into one folder and run it. **Setup → DMX interface…** also has *Virtual*, to try
everything without lights.

The fixture library is read from a `Fixtures` folder next to the program, or an installed FreeStyler-style library in
`C:\FreeStyler\Fixtures`, or the folder you give with `--fixtures DIR`. Lights you make in the Fixture Creator go into
`My_Custom_Fixtures`.

### Linux

Build it from source (see [below](#building-from-source)) and run `mothdmx`. Sound comes from PulseAudio / PipeWire:
the monitor of your output for this computer's sound, or a microphone.

### Where things are kept

A **location** is one place you light (your living room, the village hall): its lights, scenes, shows, buttons, Auto
DJ settings and the DMX and remote settings for that place. Locations and your own fixtures are kept in
`%APPDATA%\MothDMX` on Windows and `~/.config/mothdmx` on Linux. MothDMX reopens the last location at start and asks
before dropping unsaved changes (or saves them for you with **File → Autosave location on exit**).

### Command line

```text
mothdmx [--show FILE] [--demo] [--fixtures DIR]
        [--artnet IP | --sacn [UNIVERSE] | --enttec PORT]
        [--headless] [--no-remote] [--remote-port N]
        [--web-port N] [--web-pin PIN] [--no-web] [--screens]
        [--check-update] [--update]
```

`--headless` runs the engine, outputs, Auto DJ and web remote without a window (a spare computer under the decks,
driven from your phone). Flags apply to that run only. `--check-update` says whether a new version is out (exit code
2 when there is), `--update` fetches it and puts it in place (start MothDMX again to use it): handy for computers you
look after from afar.

## DMX hardware

| Output | Notes |
|---|---|
| **Enttec Open DMX** and other FT232R cables | through FTDI's `ftd2xx.dll`, or a serial port with break |
| **Enttec DMX USB Pro** and compatible widgets | |
| **Art-Net 4** | broadcast or to one node |
| **sACN (E1.31)** | multicast or unicast |
| **Virtual** | no hardware: watch it in the 3D stage, the big screen and the output monitor |

Two universes (1024 channels) at a rate you choose. If the interface is busy or unplugged, MothDMX keeps trying every
2 seconds and starts sending as soon as it's free.

**An Enttec Open DMX cable (or another FT232R cable) is ideal for small rigs and mobile DJs**: cheap, small and
powered by the USB port, for up to 512 channels. For a big rig or two universes, use a DMX USB Pro box, Art-Net or sACN.

**Don't have an interface yet?** Get an
[Enttec Open DMX USB](https://www.google.com/search?q=enttec+open+dmx+usb). Its DMX end is a 5-pin socket and most
lights have 3-pin DMX sockets, so you may also need a 5-pin to 3-pin DMX adapter (5-pin male to 3-pin female) to plug
an ordinary 3-pin DMX cable into it.

**Many DMX interfaces aren't supported yet** (other USB boxes, wireless DMX, MIDI and DMX controllers...). MothDMX is a
community project, and new interfaces only get working with help from people who own them: if yours isn't in the list,
say which one on [Discord](https://discord.gg/JQ5aVcgQ) or open an issue, help test it, or send a pull request (the
outputs are in `crates/mothdmx-core/src/output/`).

## Remote control and APIs

**REST and WebSocket** (the web server, port 8080 by default):

- `GET /api` lists every endpoint; `GET /api/state` returns everything at once.
- `POST /api/master {"value":128}`, `POST /api/programmer/color {"hex":"#ff8800"}`, `POST /api/autodj/start`,
  `POST /api/autodj/look {"name":"Fireworks"}`, `POST /api/super...`, `GET /api/dmx/0` (the live universe)...
- WebSocket `/api/ws` pushes the state about 10 times a second and takes actions; `/api/bigscreen/ws` feeds the big
  screen.
- With a PIN set, clients send `X-PIN` (or `?pin=`).

**FreeStyler-style remote protocols** (partly compatible):

| API | MothDMX |
|---|---|
| TCP on ports 3332 and 3333, 10-byte `FSOC` / `FSOD` / `FSBC` / `FSAS` frames | yes |
| SendMessage to the hidden `FS` window, `WM_USER(code, arg)` | yes (Windows) |
| `WM_COPYDATA` functions 1-7 (output and override values, load sequence, sequence options, go to step) | yes (Windows) |
| The same function codes from the web: `POST /api/command {"code":2}` or `{"fsoc":"FSOC002255"}` | yes |
| UDP, Enttec Wing, MIDI | not yet |

```bash
printf 'FSOC505255' | nc localhost 3332      # start scene 1
printf 'FSOC155128' | nc localhost 3332      # master at 50 %
printf 'FSOC002255' | nc localhost 3332      # blackout on / off
printf 'FSBC001000' | nc localhost 3332      # list the scene names
```

Codes 232 (a tapped beat), 664 (pause) and 295 (picked lights in / out) drive the Auto DJ.

## AI and privacy

Everything in MothDMX works without AI and without internet: the Auto DJ listens, finds the beat and designs its looks
on your computer. AI is an optional extra that knows things a listener can't (what song this is, what a "spooky
graveyard" looks like, what channel 7 of your light does). It uses **your own key**, or a model running on your own
computer.

### What the AI adds

| | |
|---|---|
| **A light plan for every song** | MothDMX reads what is playing (Spotify, a browser, any app with Windows media controls) or a song you type, and asks the AI from the **song's name** for its colours, its parts (intro, build, drop, breakdown) and 6-8 looks made for it. Plans are kept, so a song is only asked about once. |
| **Fresh looks while it plays** | Every few minutes the AI designs a few new looks for what is playing now: the tempo, the energy, what has played already and what you voted for. |
| **Looks for your room** | From the lights you have and where they are, once per set of lights: a crossing only your two heads can do, a chase round your walls. |
| **A party theme from a few words** | "Ibiza sunset", "a unicorn birthday": colours, gobos, looks and moments for it. |
| **The right tempo** | When the listener hears a song at half or double speed, the AI settles which it is. |
| **Recognising songs from the sound** | For music from a microphone or a DJ mix, through AudD or speech-to-text. **Off by default**, because it sends sound away. |
| **Adding a light from its manual** | The Fixture Creator's helper reads a channel chart you paste (or a photo of it), fills in the whole fixture, tests the channels with you and marks what it guessed. |
| **Gobo pictures** | Describe a gobo ("a snowflake") and get a picture for the wheel and the 3D views. Needs an OpenAI key. |

### Setting it up

It takes about two minutes, in **Setup → AI Settings…**:

1. **Choose a service**:
   - **OpenAI**: an API key from [platform.openai.com/api-keys](https://platform.openai.com/api-keys); the account
     needs some credit. (An API key is not the same as a ChatGPT subscription.)
   - **OpenRouter**: one key for hundreds of models from many makers, some of them free:
     [openrouter.ai/keys](https://openrouter.ai/keys).
   - **Other (OpenAI-compatible)**: a model on your own computer or network with LM Studio (`http://localhost:1234/v1`)
     or Ollama (`http://localhost:11434/v1`), or any server that speaks the OpenAI API. Nothing leaves your network
     and it costs nothing.
2. **Paste the key** and press **Test connection**. MothDMX checks it and fetches the list of models.
3. **Pick a model.** It has to support tools (function calling); MothDMX only lists the ones that do. A small, cheap
   model is quick and good enough. Models that can read pictures can also read a photo of a DMX chart.
4. *Optional:* paste an **AudD** token to recognise songs from the sound, then switch recognising on in the
   Auto DJ.

That's it: the next song the Auto DJ plays gets a plan, and its **AI at work** card says what the AI is doing.

### What it costs, and how to see it

The service you choose charges you, not MothDMX, and the questions are small: one per song, one for new looks every
few minutes while music plays. Nothing is asked while the Auto DJ is stopped. You can always see exactly what was
used:

- **AI at work** (Auto DJ screen): what the AI is doing now, why this look was chosen, and each step with its tokens,
  time and what was sent.
- **AI log** (AI Settings): every call this session, with tokens, the cost when the service gives it, and the exact
  text sent and received.
- An **AI** chip at the top of the window lights up whenever the AI is working.

### Privacy

- Without AI set up, the only thing MothDMX asks online is GitHub, for a new version (switch that off in **Update →
  Update settings…**).
- **Song plans and live looks** send the song's name, its tempo and energy, and a description of your lights, **never
  the sound**.
- **Recognising songs** sends about 12 seconds of sound to AudD or a speech-to-text service. It is **off by default**,
  and the screen says what was sent each time.
- **API keys are encrypted** in your location file (Windows DPAPI for your Windows user; AES-GCM with a private key
  file elsewhere), are never returned by the web API and never go into a shared `.mothsetup` file.
- Every AI feature sticks to its job: pasted text and file names are treated as data, and off-topic requests are
  refused.

## Building from source

You need [Rust](https://rustup.rs) (stable) and a C compiler.

```bash
git clone https://github.com/MothDMX/mothdmx.git mothdmx
cd mothdmx
cargo run --release -p mothdmx -- --demo            # the desktop app with the demo rig
cargo run --release -p mothdmx -- --demo --headless # no window: engine, outputs, web remote
cargo test --release --workspace                    # the tests
```

Windows build from Linux / WSL with [llvm-mingw](https://github.com/mstorsjo/llvm-mingw) on the `PATH`:

```bash
rustup target add x86_64-pc-windows-gnullvm
cargo build --release --target x86_64-pc-windows-gnullvm -p mothdmx
# ship mothdmx.exe with llvm-mingw's libunwind.dll (and its licence) next to it
```

## For developers

```text
crates/mothdmx-core   engine, fixtures, .fxt reader, scenes and shows, outputs, TCP + SendMessage APIs,
                      listening, the Auto DJ, the big screen's content
crates/mothdmx-web    web server: REST + WebSocket API, the web remote and the browser big screen (static/)
crates/mothdmx        the egui desktop app and command line
```

Handy for working on the Auto DJ without a party (the recording is raw mono 32-bit float at 44.1 kHz:
`ffmpeg -i song.mp3 -ac 1 -ar 44100 -f f32le song.f32`):

```bash
cargo run --release -p mothdmx-core --example listen -- song.f32    # what the listener hears, second by second
cargo run --release -p mothdmx-core --example autodj -- song.f32    # what the Auto DJ does with it
cargo run --release -p mothdmx-core --example rig -- location.json  # where each head lands in the room
MOTHDMX_LISTEN_FILE=song.f32 cargo run --release -p mothdmx -- --demo  # the app listening to a recording
```

`MOTHDMX_HOME=dir` keeps settings and locations out of your real ones; `MOTHDMX_VIEW=autodj` and
`MOTHDMX_OPEN=stage,bigscreen,...` open screens at start; `MOTHDMX_SIZE=w,h` sets the window size.

Contributions are welcome. MothDMX is original work: please don't add code, text, pictures, icons or fixture files
from other programs, and describe file formats and protocols in your own words.

## Licence

MothDMX is released under the [MIT licence](LICENSE), its built-in pictures included.

- The open source crates it is built on (egui / eframe, axum, tokio, serde, cpal, ring and others) and three.js are
  listed with their licences in [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md), also shown in **Help → About →
  Open source licences**.
- The Windows build ships LLVM's `libunwind.dll` (Apache 2.0 with LLVM exceptions), see
  `LICENSE-libunwind.txt` in the download.
- Fixture files and their pictures are not part of MothDMX: they are read from your own library at run time.

MothDMX is an independent project. It is not made by, or affiliated with, the authors of the software that inspired it.
