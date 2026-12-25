# Route 90 domain rules

Checked against MiWay's published feeds on 2026-12-24. IDs and times are examples and change between schedules, so code must read them from the data.

## Branches

| Branch | Headsign | `direction_id` | Colour |
|---|---|---|---|
| Terragar | 90 W Terragar To Meadowvale | 1 | Green |
| Copenhagen | 90 E Copenhagen To Meadowvale | 0 | Blue |

Both loops start at Meadowvale Town Centre Platform B (stop 2244) and end at Meadowvale Town Centre Drop Off (stop 6002).

## Service calendar

- Route 90 runs on weekdays, except where the calendar says otherwise.
- MiWay's feed has no `calendar.txt`; all service is in `calendar_dates.txt`. Support both files and require at least one.
- The timezone is America/Toronto. GTFS times count from noon minus 12 hours on the service date, which matters when clocks change, and may pass 24:00.

## Copenhagen variants

The route changes during the day. These are from the December 21 to 31, 2026 schedule:

| Leaves Meadowvale | Shape | Meadowvale GO |
|---|---|---|
| 05:20 to 08:20 | 900066 | Near the end |
| 09:10 to 15:44, and 20:22 to 23:10 | 900063 | Not served |
| 16:14 to 19:42 | 900065 | Near the start |

Always use the individual trip's own `shape_id` and stop sequence.

### One place can need several stops

Montevideo Rd at Canberra Rd has stop 2208 on one side and 2281 on the other. The morning variant serves only 2281, the afternoon variant only 2208, and the midday variant both.

A place is therefore a **set** of stops:

- **Getting off:** use the first matching stop on the trip.
- **Boarding towards Meadowvale:** use the last matching stop, to avoid riding around the loop.

## Same-bus transfers

At Meadowvale, a bus usually continues on the other branch and passengers can stay onboard. To confirm it:

1. Take the trips active on the service date, group them by `block_id` and sort by departure.
2. Pair each trip only with the next trip in its block.
3. Require the first to end at 6002, the next to start at 2244, the branch to change, and a layover of 0 to 30 minutes.
4. Otherwise, treat the transfer as unconfirmed and never say "Stay onboard".

Of 62 consecutive pairs on a weekday, 60 change branch and two are Terragar to Terragar, so alternation can't be assumed. Layovers of 0 minutes are common.

## Shapes

The loops pass close to themselves, so the nearest point on the line can be on the wrong pass. Match stops in order along the shape. Match a bus using its previous progress.

MiWay can give a bus its next trip while it is still driving to the platform. It then appears to be up to a few hundred metres into that trip, minutes before it leaves.

`shape_dist_traveled` is filled in for shapes but blank for stop times, so stop distances must be calculated.

## Live feeds

| Feed | URL |
|---|---|
| Static GTFS | https://www.miapp.ca/GTFS/google_transit.zip |
| Vehicle positions | https://www.miapp.ca/GTFS_RT/Vehicle/VehiclePositions.pb |
| Trip updates | https://www.miapp.ca/GTFS_RT/TripUpdate/TripUpdates.pb |

- Speed is often missing. Missing means unknown, not stopped. In a short recording of the whole fleet, about a quarter of buses without a speed had moved at least 25 m since their previous report, so movement is worked out from the last two reports.
- Trip updates keep served stops for a while, with times in the past. A bus waiting at a stop keeps getting a new time just after its latest report.
- To decide whether a bus has left, compare the predicted time with the bus's latest report, not with the clock. Treat it as gone when the time is more than a minute earlier, or five minutes if the bus was last seen at the stop.
- Trip IDs may be missing or absent from the loaded schedule. One bad vehicle must not break the response.
