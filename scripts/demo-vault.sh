#!/usr/bin/env bash
# Build a small made-up vault for screenshots and demos: a few linked and
# annotated notes about a fictional trip and some reading, in folders.
# Every name, place and number in it is invented.
#
#   scripts/demo-vault.sh <dir>        # <dir> must not exist yet; the vault
#                                      # is <dir>/demo.cerbo
#
# Uses `cerbo` from PATH, or CERBO_BIN.
set -euo pipefail

dir=${1:?usage: demo-vault.sh <dir>}
[ -e "$dir" ] && { echo "$dir already exists" >&2; exit 1; }
cerbo=${CERBO_BIN:-cerbo}
mkdir -p "$dir"
cd "$dir"
"$cerbo" init Demo > /dev/null
cd demo.cerbo

new() { "$cerbo" page create --json "$1" | sed 's/.*"uuid":"\([^"]*\)".*/\1/'; }
write() { "$cerbo" page write "$1" "$2" > /dev/null; }
move() { "$cerbo" page move "$1" "$2" > /dev/null; }

lisbon=$(new "Lisbon trip")
packing=$(new "Packing list")
food=$(new "Places to eat")
book=$(new "The Shape of Rivers")
habits=$(new "Reading habits")
ideas=$(new "Ideas inbox")
garden=$(new "Balcony garden")

write "$lisbon" "# Lisbon trip

Four days in May with [Mira Okafor]{schema:Person}. We land at 09:40 and
stay near [Alfama]{schema:Place}, a short walk from the river.

## Plan

- Day 1: tram 28 up the hill, sunset at the [Miradouro da Graça]{schema:Place}
- Day 2: day trip to [Sintra]{schema:Place}, train from Rossio
- Day 3: tiles museum, then dinner from [places to eat](cerbo:///$food)
- Day 4: slow morning, flight at 18:15

## Budget

Rooms are 137 € a night. Keep the rest in the [packing list](cerbo:///$packing).

> Ask Mira whether she still has the offline maps.
"

write "$packing" "# Packing list

For the [Lisbon trip](cerbo:///$lisbon).

- [x] Passport
- [x] Charger and plug adapter
- [ ] Light jacket for the evenings
- [ ] Walking shoes
- [ ] [The Shape of Rivers](cerbo:///$book) for the flight
"

write "$food" "# Places to eat

Collected for the [Lisbon trip](cerbo:///$lisbon).

| Place | Area | Why |
|---|---|---|
| [Casa do Pátio]{schema:Restaurant} | Alfama | grilled sardines |
| [Tasca Verde]{schema:Restaurant} | Graça | vegetarian plates |
| [Pastelaria Sol]{schema:Bakery} | Belém | custard tarts, go early |
"

write "$book" "# The Shape of Rivers

A novel by [Ines Halvorsen]{schema:Person}, read in March.

A cartographer maps a delta that keeps moving. The book is about how a map
is always a little out of date, and why that is fine.

## Quotes I liked

> Every river is a rumour of the sea.

See also: [reading habits](cerbo:///$habits).
"

write "$habits" "# Reading habits

- Twenty pages before sleep, phone in another room
- Notes go into Cerbo the same evening, with a link to the book
- One novel, one non-fiction at a time

Currently: [The Shape of Rivers](cerbo:///$book).
"

write "$ideas" "# Ideas inbox

- A map of every café we liked, built from [places to eat](cerbo:///$food)
- Grow basil on the [balcony](cerbo:///$garden) again
- Write up the [Lisbon trip](cerbo:///$lisbon) for Mira
"

write "$garden" "# Balcony garden

Basil, thyme and two tomato plants. Water every second evening; tomatoes
need a stake by June.
"

move "$lisbon" travel
move "$packing" travel
move "$food" travel
move "$book" reading
move "$habits" reading
move "$garden" home

echo "$lisbon"
