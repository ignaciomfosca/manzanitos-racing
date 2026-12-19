# What GT7 sends: the saved data

Every recording keeps the full packets exactly as the PS5 sent them, about 60 a second, so nothing is lost. These are all the values inside each packet. `backend/src/gt7.rs` decodes them.

The **Your lap** column shows the range from Memph's two saved laps (Jaguar F-type Gr.3, `tests/recordings/sample-laps.bin`). Type **A** values are always there, **B** and **~** values only when GT7 sends the bigger packet type (we ask for `~`).

## Driving

| Value | Field in code | Unit | Type | Your lap |
|---|---|---|---|---|
| Speed | `speed_kmh` | km/h | A | 0 to 267 |
| Engine RPM | `rpm` | rpm | A | up to 7,132 |
| Shift light start and full | `rpm_alert_min`, `rpm_alert_max` | rpm | A | 6,800 and 7,000 |
| Gear | `gear` | 0 = R, 15 = N | A | 1 to 6 |
| Suggested gear | `suggested_gear` | gear, 15 = none | A | |
| Throttle | `throttle_pct` | % | A | 0 to 100 |
| Brake | `brake_pct` | % | A | 0 to 100 |
| Throttle after traction control | `throttle_filtered_pct` | % | ~ | 0 to 100 |
| Brake after ABS | `brake_filtered_pct` | % | ~ | 0 to 100 |
| Clutch pedal | `clutch_pedal` | 0 to 1 | A | |
| Clutch engagement | `clutch_engagement` | 0 to 1 | A | |
| RPM after the clutch | `rpm_after_clutch` | rpm | A | |
| Steering wheel angle | `steering_deg` | degrees | B | -147 to 163 |
| Steering speed | `steering_speed` | degrees/s (to confirm) | B | -245 to 255 |

## Laps and timing

| Value | Field in code | Unit | Type | Your lap |
|---|---|---|---|---|
| Current lap | `lap` | number | A | 7 to 9 |
| Total laps | `total_laps` | number, 0 in time trial | A | 0 |
| Best lap | `best_lap_ms` | milliseconds | A | 1:50.809 |
| Last lap | `last_lap_ms` | milliseconds | A | |
| In-game time of day | `time_of_day_ms` | ms since midnight | A | 20:11 to 20:15 |
| Starting position | `start_position` | number, before the start only | A | |
| Cars in race | `cars_in_race` | number, before the start only | A | |

## Fuel and engine

| Value | Field in code | Unit | Type | Your lap |
|---|---|---|---|---|
| Fuel level | `fuel_level` | liters (EVs: battery) | A | 100 (fuel use off) |
| Fuel capacity | `fuel_capacity` | liters | A | 100 |
| Turbo boost | `boost_bar` | bar | A | no turbo |
| Oil pressure | `oil_pressure_bar` | bar | A | 6.0 to 6.7 |
| Water temperature | `water_temp_c` | °C | A | always 85 |
| Oil temperature | `oil_temp_c` | °C | A | always 110 |
| Energy recovery | `energy_recovery` | unknown | ~ | 0 (not a hybrid) |

## Tyres and suspension (FL, FR, RL, RR)

| Value | Field in code | Unit | Type | Your lap |
|---|---|---|---|---|
| Tyre temperature | `tyre_temp_c` | °C | A | 59 to 88 |
| Wheel speed | `wheel_rps` | radians/s, negative = forward | A | |
| Tyre radius | `tyre_radius_m` | meters | A | 0.34 front, 0.36 rear |
| Suspension height | `suspension_m` | meters | A | 0.24 to 0.32 |
| Torque per wheel | `wheel_torque` | unknown | ~ | 0 on this car |
| Ride height | `ride_height_m` | meters | A | 0.03 to 0.13 |

## Motion and position

| Value | Field in code | Unit | Type | Your lap |
|---|---|---|---|---|
| Position X, Y, Z | `position_xyz` | meters | A | track is about 0.8 by 1.7 km and flat |
| Velocity X, Y, Z | `velocity_xyz` | m/s | A | |
| Pitch, yaw, roll | `rotation_pyr` | -1 to 1 | A | |
| Heading | `heading_north` | 1 = north, 0 = south | A | |
| Rotation speed X, Y, Z | `angular_velocity_xyz` | radians/s | A | |
| Lateral G (sway) | `g_lateral` | G | B | -2.5 to 3.0 |
| Longitudinal G (surge) | `g_longitudinal` | G, minus = braking | B | -2.8 to 1.1 |
| Vertical G (heave) | `g_vertical` | G | B | -0.9 to 1.6 |
| Road slope | `road_plane_xyz` | vector | A | |
| Road plane distance | `road_plane_distance` | meters | A | |

## Car and status

| Value | Field in code | Unit | Type | Your lap |
|---|---|---|---|---|
| Car ID | `car_id` | number (name from `backend/data/cars.csv`) | A | 2184 = Jaguar F-type Gr.3 |
| Gear ratios | `gear_ratios` | list | A | 6 gears, 2.975 to 1.161 |
| Top speed with this gearing | `top_speed_gearing_kmh` | km/h | A | 295 |
| Transmission top speed | `transmission_top_speed` | ratio (to confirm) | A | 4.105 |
| On track, paused, loading | `on_track`, `paused`, `loading` | yes/no | A | |
| In gear, has turbo, rev limiter | `in_gear`, `has_turbo`, `rev_limiter` | yes/no | A | |
| Handbrake, lights, high and low beam | `handbrake`, `lights`, `high_beam`, `low_beam` | yes/no | A | |
| ASM and TCS working | `asm_active`, `tcs_active` | yes/no | A | |
| Packet number | `packet_id` | number, +1 every frame | A | |

## Calculated by the dashboard

GT7 does not send these. `backend/src/session.rs` works them out: current lap time, live delta to your best lap, predicted lap time, lap history, track map (from your best lap), wheel slip with lock-up and wheelspin warnings, fuel per lap and laps of fuel left, and top speed.

Car names come from the community list at [ddm999/gt7info](https://github.com/ddm999/gt7info) (MIT-0).
