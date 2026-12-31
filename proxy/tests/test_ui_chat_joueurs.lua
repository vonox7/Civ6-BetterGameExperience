-- Off-game test of src/ui_chat_joueurs.lua, added to the end of ChatPanel.lua:
--   lua proxy/tests/test_ui_chat_joueurs.lua [ChatPanel.lua of the game]
-- Without the game's file, a stand-in with the functions the block wraps.

local dir = arg and arg[0] and arg[0]:match("^(.*)[/\\]") or TEST_DIR or ".";
local function ReadFile(path)
	local f = assert(io.open(path, "rb"));
	local s = f:read("*a");
	f:close();
	return s;
end
local BLOCK = ReadFile(dir .. "/../src/ui_chat_joueurs.lua");
local GAME = arg and arg[1] or TEST_GAME;
local loadtext = loadstring or load;

local STANDIN = [==[
local m_playerListEntries = {};
function IsFriendRequestValidPull(iPlayerID) return true; end
local g_playerListPullData = { { name = "KICK", isValidFunction = function() return false end }, { name = "PLAYERACTION_FRIENDREQUEST", isValidFunction = IsFriendRequestValidPull } };
function TogglePlayerListPanel() Controls.PlayerListPanel:SetHide(not Controls.PlayerListPanel:IsHidden()); end
function PopulatePlayerPull(iPlayerID, pullDown, data)
	pullDown:ClearEntries();
	local n = 0;
	for i, pair in ipairs(data) do
		if pair.isValidFunction(iPlayerID) then
			local c = {};
			pullDown:BuildEntry("InstanceOne", c);
			c.Button:LocalizeAndSetText(pair.name);
			n = n + 1;
		end
	end
	return n;
end
function UpdatePlayerEntry(iPlayerID)
	if m_playerListEntries[iPlayerID] == nil then
		local e = {};
		ContextPtr:BuildInstanceForControl("PlayerListEntry", e, Controls.PlayerListStack);
		m_playerListEntries[iPlayerID] = e;
	end
	PopulatePlayerPull(iPlayerID, m_playerListEntries[iPlayerID].PlayerListPull, g_playerListPullData);
end
function BuildPlayerList()
	m_playerListEntries = {};
	Controls.PlayerListStack:DestroyAllChildren();
	for _, id in ipairs(GameConfiguration.GetInUsePlayerIDs()) do
		if PlayerConfigurations[id]:IsHuman() then UpdatePlayerEntry(id); end
	end
end
Events.PlayerInfoChanged.Add(function() BuildPlayerList(); end);
Events.GameConfigChanged.Add(function() BuildPlayerList(); end);
Events.MultiplayerSnapshotProcessed.Add(function(id) UpdatePlayerEntry(id); end);
Controls.ShowPlayerListButton:RegisterCallback(Mouse.eLClick, TogglePlayerListPanel);
BuildPlayerList();
]==];

-- Any control: unknown methods do nothing, sizes are 0, unknown fields are controls.
local built, read, friends = 0, 0, {};
local function Control()
	local c = { hidden = false, callbacks = {}, entries = {} };
	c.IsHidden = function() return c.hidden; end
	c.SetHide = function(_, h) c.hidden = h; end
	c.RegisterCallback = function(_, _, f) c.click = f; end
	c.ClearEntries = function() c.entries = {}; end
	c.BuildEntry = function(_, _, t)
		t.Button = Control();
		t.Button.LocalizeAndSetText = function(_, s) c.entries[#c.entries + 1] = s; end
	end
	c.GetScrollBar = function() return Control(); end
	c.GetButton = c.GetScrollBar;
	c.GetTextControl = c.GetScrollBar;
	c.GetParent = c.GetScrollBar;
	c.GetText = function() return ""; end
	c.GetChildren = function() return {}; end
	return setmetatable(c, { __index = function(_, k)
		if k:match("^Get.*Size") or k:match("^GetOffset") then return function() return 0; end end
		return function() end;
	end });
end
local controls = {};
Controls = setmetatable({}, { __index = function(_, k)
	controls[k] = controls[k] or Control();
	return controls[k];
end });
Controls.PlayerListPanel:SetHide(true);
local entries = {};
Controls.PlayerListStack.DestroyAllChildren = function() entries = {}; end
ContextPtr = Control();
ContextPtr.BuildInstanceForControl = function(_, _, t)
	built = built + 1;
	setmetatable(t, { __index = function(_, k) local c = Control(); rawset(t, k, c); return c; end });
	entries[#entries + 1] = t;
end
ContextPtr.LookUpControl = function() return Control(); end
local function Bus()
	return setmetatable({}, { __index = function(t, k)
		local e = { list = {} };
		e.Add = function(f) e.list[#e.list + 1] = assert(f); end
		e.Remove = function() end
		setmetatable(e, { __call = function(_, ...) for _, f in ipairs(e.list) do f(...); end end });
		rawset(t, k, e);
		return e;
	end });
end
Events, LuaEvents = Bus(), Bus();
local function Nop() end
local function Enum() return setmetatable({}, { __index = function(_, k) return k; end }); end
include = Nop;
Mouse, Drag, SystemUpdateUI, ChatTargetTypes, KickVoteReasonType, KickVoteResultType, TransportType, NetworkPlatform, FireWireTypes, MouseEvents, KeyEvents =
	Enum(), Enum(), Enum(), Enum(), Enum(), Enum(), Enum(), Enum(), Enum(), Enum(), Enum();
InstanceManager = { new = Control };
UI = { PlaySound = Nop };
UIManager = Control();
Options = { GetUserOption = function() return 0; end };
Locale = { Lookup = function(s) return s; end };
for _, f in ipairs({ "PlayerTarget_OnPlayerInfoChanged", "UpdateNetConnectionIcon", "UpdateNetConnectionLabel", "ChatPrintHelpHint", "PopulateTargetPull" }) do
	_G[f] = Nop;
end
GetNoPlayerTargetID = function() return -1; end
CanInviteFriends = function() return false; end
CanMakeFriends = function() return true; end
local steam = {
	GetFriendCount = function() return #friends; end,
	GetFriendByIndex = function(_, i) read = read + 1; return { ID = friends[i + 1] }; end,
};
local host = 0;
Network = {
	GetFriends = function() return steam; end, GetTransportType = Nop, GetNetworkPlatform = Nop,
	IsGameHost = function() return false; end, IsPlayerKicked = function() return false; end,
	IsPlayerConnected = function() return true; end, GetGameHostPlayerID = function() return host; end,
	GetLocalPlayerID = function() return 0; end,
	HasKickVotedStarted = Nop, HasVotedToKick = Nop,
};
Game = { GetLocalPlayer = function() return 0; end };
local ids = { 0, 1, 2, 3 };
GameConfiguration = {
	GetInUsePlayerIDs = function() return ids; end, GetValue = function() return false; end,
	IsNetworkMultiplayer = function() return true; end, IsInternetMultiplayer = function() return true; end,
	IsPlayByCloud = function() return false; end,
};
PlayerConfigurations = {};
for id = 0, 3 do
	PlayerConfigurations[id] = {
		IsHuman = function() return true; end, IsAlive = function() return true; end,
		GetSlotStatus = function() return 1; end, GetSlotName = function() return "p" .. id; end,
		GetPlayerName = function() return "p" .. id; end,
		GetNetworkIdentifer = function() return "steam" .. id; end,
	};
end
for i = 1, 300 do friends[i] = "friend" .. i; end
friends[300] = "steam2";

local text = GAME and ReadFile(GAME):gsub("^\239\187\191", "") or STANDIN;
for _, t in ipairs({ "table", "number", "string", "boolean", "ifunction" }) do
	text = text:gsub("([%w_%)%]])%s*:%s*" .. t .. "%f[^%w_(]", "%1");
end
local printed = {};
print_ = print;
print = function(s) printed[#printed + 1] = s; end
-- The block twice, as when a mod includes the file again: it must wrap once.
assert(loadtext(text .. "\n" .. BLOCK .. "\n" .. BLOCK, "=ChatPanel"))();
print = print_;
assert(#printed == 0, printed[1]);

-- Closed: pins, pauses and snapshots build nothing and read no friend.
built, read = 0, 0;
for _ = 1, 50 do
	Events.PlayerInfoChanged(1);
	Events.GameConfigChanged();
	Events.MultiplayerSnapshotProcessed(1);
end
assert(built == 0 and read == 0, "the closed list still works");

-- Opened: up to date, friends read once, and only strangers can be added.
local click = Controls.ShowPlayerListButton.click;
ids = { 0, 1, 2 };
click();
assert(not Controls.PlayerListPanel:IsHidden());
assert(built == 3 and #entries == 3, "rebuilt once on opening");
assert(read == 300, "friends read once: " .. read);
assert(#entries[1].PlayerListPull.entries == 0, "not oneself");
assert(entries[2].PlayerListPull.entries[1] == "PLAYERACTION_FRIENDREQUEST", "a stranger");
assert(#entries[3].PlayerListPull.entries == 0, "a friend");

-- Open: still follows the game, without reading the friends again.
ids = { 0, 1, 2, 3 };
Events.PlayerInfoChanged(3);
assert(#entries == 4 and read == 300, "open list follows the players");
Events.MultiplayerSnapshotProcessed(3);
assert(#entries == 4 and read == 300);

-- Closed and reopened with nothing changed: nothing to rebuild.
built = 0;
click();
click();
assert(built == 0 and #entries == 4);
click();
Events.GameConfigChanged();
click();
assert(built == 4 and #entries == 4 and read == 300);

print("test_ui_chat_joueurs : ok" .. (GAME and " (game's file)" or ""));
