<p align="center"><img src="brand/kosh-icon.svg" width="96" alt=""></p>
<h1 align="center">Kosh</h1>

<p align="center">A live 3D map, route planner and decision lab for the waste collection of Prishtina.<br><i>Kosh</i> is Albanian for bin. One program, written in Rust. No account, no cloud.</p>

![Prishtina in 3D with simulated garbage trucks, containers and a list of rounds](media/1-trucks.jpg)

**All trucks and fill levels are simulated.** Real GPS trackers can be connected, but none has been yet. Kosh is an independent project
and has no connection with the city or with KRM Pastrimi. [What is real and what is not](#what-is-real-what-is-not).

## Open it

Download `kosh-windows-x64.zip` from the [releases](https://github.com/diellirexhaj/kosh/releases) and unpack it. The file is not signed,
so Windows may show "Windows protected your PC": choose *More info*, then *Run anyway*.

Double-click `start.cmd`. The map opens at http://localhost:4690. Close the black window to stop.

`start-with-phones.cmd` also lets phones and GPS trackers in the same network connect. The window then
shows a key. Without it, others can only look at the public report page, send a report or send a position.

![One truck with its round, the next stop and the time it will be done](media/2-round.jpg)

## What it does

- **Trucks:** every truck is a card: where it is, where it ends, the next stop and when it will be done. Open one for its whole round
  with a time for every stop, follow it in 3D or ride along. Finish times leave out the trips to the landfill.
- **City:** how full everything is, what was collected since midnight, and whether the landfill is open.
- **Bins:** 496 collection points with fill level. Containers fill, overflow and get bags piled next to them.
- **Five trucks, five containers:** large and medium rear loader, mini tipper, crane truck, skip loader; steel, plastic, house bin,
  underground, open skip. Each has its own 3D model and its own job: only the crane truck can empty an underground container.
- **Garage:** every model to turn and look at, with its moving parts, and a one-click trial of underground containers or skips.
- **Statistics** (chart button): the last week as charts, containers by kind, quarters with the worst first.
- **Playback bar**, opens upwards: what every truck did in the last 6, 12 or 24 hours, sortable tables, a log, and a command line (`help` lists all, Ctrl K jumps there).
- **Rounds and fleet** (slider button): switch between the published 2021 rounds and rounds worked out by need. Change the number of trucks,
  the landfill hours, mark a truck as broken, send the nearest one somewhere.
- **Places:** choose how far people should have to walk. Kosh finds new places for the containers and shows before and after.
- **What if:** up to six cases, each lived through for two weeks, compared side by side.
- **Reports:** `/report` is a phone page for residents, with photo. `/driver` is a screen for the driver.
- **Look back**, faster time, day and night by the real position of the sun, English and Albanian, CSV, GeoJSON and GPX files.

![The five truck models in the garage](media/3-garage.jpg)

## Connect a real truck

In the app: the slider button at the top, "Connect a real truck". Two ways work:

1. A phone with the free Traccar Client app, server address `http://<this computer>:4690/gps`.
2. A fleet tracker with Teltonika Codec 8 or 8 Extended, sent to port 5027.

Real trucks are lime green and marked "Real GPS". All others are marked "Simulated".

## What is real, what is not

**Real**
- Streets, one-way rules, turn bans, building outlines (OpenStreetMap, 23 December 2026), hills.
- The weekly rounds, their streets, container numbers and house-bin streets: operational plan of KRM Pastrimi, July 2021.
  205 rounds a week. 97% of the container lifts in it could be placed on a street.
- Landfill open until midnight since 1 October 2026; 17 trucks (14 for homes, 3 for businesses): Prishtina Insight, 2026 and 2025.

**Simulated**
- Every truck without the "Real GPS" mark, and how full every bin is.

**Estimated**
- The exact spot of each container. The plan names only the street.
- Where people live: 190,000 people spread over the floor space of homes, 0.805 kg a day each.
- What kind each truck and container is. Sources give only 17 trucks and 1.1 m³. The split into 12 large and 5 medium trucks,
  the three service vehicles (mini, crane, skip) and who has steel or plastic are our assumption. The 2021 plan has no underground containers or skips.
- Speeds, time per stop, 8 t per large truck, 110 kg per container, diesel at 1.35 €, wages at 3.60 € an hour, three people per truck,
  landfill opening at 06:00, the truck yard, and the last 3.5 km of road to Mirash, which lie outside the map.

**Not proven**
- Nobody from the city or the company has checked the model. The plan is from 2021.
- No truck has driven one of these rounds. The savings below are model results, not promises.
- No real phone or tracker has been connected. Both ways in were tested with made-up signals.
- The Albanian text has not been read by a native speaker.

## What the model says (one week, 17 trucks: 12 large, 5 medium)

| | 2021 plan | By need | By need, new places (200 m) |
|---|---|---|---|
| Points overflowing | 24.3% | 2.0% | 0.0% |
| Driven a day | 1,775 km | 1,071 km | 1,133 km |
| Diesel a day | 1,226 L | 785 L | 843 L |
| Average walk to a container | 184 m | 184 m | 99 m |

More trucks alone did not help in the model: with 30 trucks the 2021 plan still overflows at 22.4% of the points.
The 2021 plan is at a disadvantage here, because crews in real life surely adapt. Good for comparing, not for quoting as fact.

## For developers

    cargo build --release                                      # one program, the web pages are inside
    cargo test --release                                       # solver against exact answers, tracker packets, clock
    kosh --port 4691 --gps-port 5028 --state <empty folder>    # then, in a second window:
    python tools/check.py 4691 5028 <that folder>              # every endpoint and both tracker ways
    kosh try                                                   # the cases above in the terminal

Set `KOSH_WEB=web` to work on the pages without building. `src/solve.rs` plans rounds (ruin and recreate),
`src/place.rs` places bins, `src/sim.rs` runs the city, `src/gps.rs` reads trackers.
`tools/plan.py` reads the PDF plan, `bake/` makes `city/world.bin` from the map of [PATENTA](https://github.com/diellirexhaj/patenta),
`models/build.py` makes the 3D models in Blender. `tools/package.ps1` makes the download. `start.cmd` expects `kosh.exe` beside it.

## Licence and sources

The code and the models are under the [MIT licence](LICENSE). The map in `city/` is made from OpenStreetMap and stays
© OpenStreetMap contributors under the [Open Database License](https://opendatacommons.org/licenses/odbl/1-0/): if you publish a changed
version of it, share it under the same licence. Packages inside the program: [THIRD-PARTY.md](THIRD-PARTY.md).

`data/plan-2021.json` holds the facts read from the public plan (streets, days, container numbers), not the document itself.

Elevation: Terrain Tiles (Mapzen, AWS Open Data).
Building heights in part: European Union, Copernicus Land Monitoring Service, Urban Atlas Building Height 2012, modified.
Landmarks from PATENTA (MIT). three.js (MIT). Inter (SIL Open Font License).
Plan: https://www.prishtinaonline.com/uploads/plani_operativ.pdf
