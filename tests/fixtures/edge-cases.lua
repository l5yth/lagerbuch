-- SPDX-FileCopyrightText: 2026-2027 l5yth
-- SPDX-License-Identifier: Apache-2.0
--
-- Synthetic test data: the odd cases. Missing details, the old bank layout,
-- an item without a usable link, one name on two realms, a guild that is
-- not in the file, and two warbands. Slots the addon did not record: a bag
-- position without a bag, a bank tab not yet scanned, a guild tab the
-- character cannot view, and a void value that is not a slot. No real
-- account, character or player id appears in this file.

SYNDICATOR_DATA = {
["Characters"] = {
["Hilda Kupferkessel-RP"] = {
["details"] = {
["guild"] = "Zur Probe-RP",
["className"] = "WARRIOR",
["race"] = "Dwarf",
["faction"] = "Alliance",
["character"] = "Hilda Kupferkessel",
["realm"] = "RP",
},
["money"] = 12345,
["bags"] = {
{
{
["itemCount"] = 20,
["itemID"] = 2770,
["isBound"] = false,
["quality"] = 1,
["itemLink"] = "|cnIQ1:|Hitem:2770::::::::25:1487:::::::::|h[Copper Ore]|h|r",
},
{
},
{
["itemCount"] = 5,
["itemID"] = 2770,
["itemLink"] = "|cnIQ1:|Hitem:2770::::::::25:1487:::::::::|h[Copper Ore]|h|r",
},
},
{
},
},
["bankTabs"] = {
{
["name"] = "Tab 1",
["slots"] = {
{
["itemCount"] = 3,
["itemID"] = 2770,
["quality"] = 1,
["itemLink"] = "|cnIQ1:|Hitem:2770::::::::25:1487:::::::::|h[Copper Ore]|h|r",
},
{
["itemID"] = 9779,
["isBound"] = true,
["quality"] = 2,
["itemLink"] = "|cnIQ2:|Hitem:9779::::::::25:1487:::1:12720::::::|h[Bandit Cloak of the Owl]|h|r",
},
},
},
{
["name"] = "Tab 2",
["slots"] = {
},
},
},
["bank"] = {
{
{
["itemID"] = 9779,
["isBound"] = true,
["quality"] = 2,
["itemLink"] = "|cnIQ2:|Hitem:9779::::::::25:1487:::1:12721::::::|h[Bandit Cloak of the Bear]|h|r",
},
},
},
["mail"] = {
{
["itemCount"] = 2,
["itemID"] = 4240,
["itemLink"] = "|cnIQ1:|Hitem:4240::::::::8:1488::::::::Player-1-0000CCCC:|h[Woolen Bag]|h|r",
},
},
["auctions"] = {
{
["auctionID"] = 1,
["itemID"] = 10938,
["itemCount"] = 7,
["expirationTime"] = 1800000000,
["quality"] = 2,
["itemLink"] = "|cnIQ2:|Hitem:10938|h[Lesser Magic Essence]|h|r",
},
},
["equipped"] = {
{
},
{
["itemID"] = 6786,
["quality"] = 1,
},
},
["containerInfo"] = {
["bags"] = {
{
["itemID"] = 4240,
["itemLink"] = "|cnIQ1:|Hitem:4240|h[Woolen Bag]|h|r",
},
},
},
["void"] = {
{
{
["itemID"] = 111,
["itemLink"] = "|h[]|h",
},
{
},
7,
},
},
},
["Hilda Kupferkessel-Elsewhere"] = {
["money"] = -5,
},
["Solo"] = {
["details"] = {
["guild"] = "Gone-RP",
},
},
},
["Guilds"] = {
["Zur Probe-RP"] = {
["money"] = 88,
["details"] = {
["guild"] = "Zur Probe",
["realm"] = "RP",
},
["bank"] = {
{
["slots"] = {
{
["itemID"] = 2589,
["itemCount"] = 40,
["itemLink"] = "|cnIQ1:|Hitem:2589|h[Linen Cloth]|h|r",
},
},
},
{
["isViewable"] = false,
["name"] = "Officers",
["slots"] = {
},
},
},
},
["Anonymous-RP"] = {
},
},
["Warband"] = {
{
["money"] = 100,
["bank"] = {
{
["slots"] = {
{
["itemID"] = 6948,
["itemLink"] = "|cnIQ1:|Hitem:6948|h[Hearthstone]|h|r",
},
{
},
},
},
},
},
{
["money"] = 1,
["bank"] = {
{
["slots"] = {
{
},
},
},
},
},
},
}
