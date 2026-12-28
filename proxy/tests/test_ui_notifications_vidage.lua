-- Off-game test of src/ui_notifications_vidage.lua and of the button of src/mods/notifications.lua:
--   lua proxy/tests/test_ui_notifications_vidage.lua [Assets folder of the game]
-- 1. A small panel written for this test, with the same way of emptying itself as the game's: a
--    refresh while two notifications are stacked. Without the block, the next notification uses a
--    destroyed control (the bug of the game); with it, none is used and all are shown again.
-- 2. The same on the NotificationPanel.lua and InstanceManager.lua of the installed game, with and
--    without the "clear all" button. Skipped if the game is not found.
-- A control only notes that it was used after its destruction: the game does not check that.

local dir = arg[0]:match("^(.*)[/\\]") or ".";
local function ReadFile(path)
	local f = assert(io.open(path, "rb"));
	local s = f:read("a");
	f:close();
	return s;
end
local BLOCK = ReadFile(dir .. "/../src/ui_notifications_vidage.lua");
local BUTTON = ReadFile(dir .. "/../src/mods/notifications.lua");

local failures = 0;
local function Check(cond, what)
	if cond then
		print("ok    " .. what);
	else
		failures = failures + 1;
		print("ECHEC " .. what);
	end
end

-- ---------------------------------------------------------------------------
-- The part of the game's behaviour that matters, in our own words.
local PANEL = [[
local m_notifications = {};
m_genericItemIM = InstanceManager:new("ItemInstance", "Top", Controls.ScrollStack);

function GetNotificationEntry(playerID, id)
	for _, entry in pairs(m_notifications[playerID] or {}) do
		for _, other in ipairs(entry.m_IDs) do
			if other == id then return entry; end
		end
	end
end

function ReleaseNotificationEntry(playerID, id, isShuttingDown)
	local entry = GetNotificationEntry(playerID, id);
	if entry == nil then return; end
	for i, other in ipairs(entry.m_IDs) do
		if other == id then table.remove(entry.m_IDs, i); break; end
	end
	if #entry.m_IDs == 0 then
		entry.m_Instance.MouseInArea:ClearMouseOverCallback();
		m_genericItemIM:ReleaseInstance(entry.m_Instance);
		m_notifications[playerID][entry.m_TypeName] = nil;
	end
end

function OnDefaultAddNotification(pNotification)
	local playerID, id, typeName = pNotification:GetPlayerID(), pNotification:GetID(), pNotification:GetTypeName();
	m_notifications[playerID] = m_notifications[playerID] or {};
	local entry = m_notifications[playerID][typeName];
	if entry == nil then
		entry = { m_TypeName = typeName, m_IDs = {}, m_Instance = m_genericItemIM:GetInstance() };
		m_notifications[playerID][typeName] = entry;
	elseif GetNotificationEntry(playerID, id) then
		return;
	end
	table.insert(entry.m_IDs, id);
	if #entry.m_IDs > 1 then
		entry.m_Instance.LeftArrow:RegisterCallback(Mouse.eLClick, function() end);
	end
end

function OnNotificationAdded(playerID, id)
	if playerID == Game.GetLocalPlayer() then
		OnDefaultAddNotification(NotificationManager.Find(playerID, id));
	end
end

function OnNotificationDismissed(playerID, id)
	if playerID == Game.GetLocalPlayer() then ReleaseNotificationEntry(playerID, id); end
end

function ClearNotifications()
	for playerID, playerTable in pairs(m_notifications) do
		for _, entry in pairs(playerTable) do
			for _, id in ipairs(entry.m_IDs) do
				ReleaseNotificationEntry(playerID, id, true);
			end
		end
	end
end

function OnNotificationRefreshRequested()
	ClearNotifications();
	Controls.ScrollStack:DestroyAllChildren();
	m_genericItemIM:DestroyInstances();
end

function OnLocalPlayerChanged()
	ClearNotifications();
	NotificationManager.RestoreVisualState(Game.GetLocalPlayer());
end

function LateInitialize() end

include("NotificationPanel_", true);
]];

-- Instance manager with a pool, for PANEL.
local MANAGER = [[
InstanceManager = {};
InstanceManager.__index = InstanceManager;
function InstanceManager:new(name, root, parent)
	return setmetatable({ name = name, root = root, parent = parent, m_AllocatedInstances = {}, free = {} }, self);
end
function InstanceManager:GetInstance()
	local instance = table.remove(self.free);
	if instance == nil then
		instance = {};
		ContextPtr:BuildInstanceForControl(self.name, instance, self.parent);
	end
	instance[self.root]:SetHide(false);
	table.insert(self.m_AllocatedInstances, instance);
	return instance;
end
function InstanceManager:ReleaseInstance(instance)
	for i, other in ipairs(self.m_AllocatedInstances) do
		if other == instance then
			instance[self.root]:SetHide(true);
			table.remove(self.m_AllocatedInstances, i);
			table.insert(self.free, instance);
			return;
		end
	end
end
function InstanceManager:DestroyInstances()
	while #self.m_AllocatedInstances > 0 do self:ReleaseInstance(self.m_AllocatedInstances[1]); end
	for _, instance in ipairs(self.free) do self.parent:DestroyChild(instance[self.root]); end
	self.free = {};
end
]];

-- ---------------------------------------------------------------------------
-- The game around the panel: controls, notifications and the engine's queue of events.
local function NewGame(manager, panel, withButton, withFix)
	local m = { player = 0, list = {}, queue = {}, usedDead = {}, nextID = 1, printed = {} };

	local NewControl;
	local function Dead(c)
		return c.dead or (c.parent and Dead(c.parent));
	end
	local results = { GetSizeX = 10, GetSizeY = 10, GetOffsetX = 0, GetOffsetY = 0,
		IsVisible = false, IsStopped = true, IsReversing = false, IsInPause = false, HasMouseOver = false };
	local class = {};
	-- The game looks for the pointer among the children and does not follow it.
	function class:DestroyChild(child)
		if child.parent == self then child.dead = true; end
	end
	function class:DestroyAllChildren()
		for _, child in ipairs(self.children) do
			if child.parent == self then child.dead = true; end
		end
		self.children = {};
	end
	NewControl = function(name, parent)
		local c = { name = name, parent = parent or false, dead = false, children = {}, hidden = false };
		if parent ~= nil then table.insert(parent.children, c); end
		return setmetatable(c, { __index = function(_, method)
			if class[method] then return class[method]; end
			return function(self, value)
				if Dead(self) then table.insert(m.usedDead, name .. ":" .. method); end
				if method == "SetHide" then self.hidden = value; end
				return results[method];
			end;
		end });
	end;

	local function Any(value)
		return setmetatable({}, { __index = function(t, k)
			local v = value(k);
			rawset(t, k, v);
			return v;
		end });
	end
	local function Nothing() end

	local env = setmetatable({}, { __index = _G });
	env.print = function(s) table.insert(m.printed, tostring(s)); end;
	env.include = Nothing;
	env.BGD_Txt = function(s) return s; end;
	env.table = setmetatable({ count = function(t)
		local n = 0;
		for _ in pairs(t) do n = n + 1; end
		return n;
	end }, { __index = table });
	env.Mouse = { eLClick = "L", eRClick = "R" };
	env.Controls = Any(function(name) return NewControl(name); end);
	env.ContextPtr = {
		LookUpControl = Nothing, SetHide = Nothing, SetInitHandler = Nothing, SetShutdown = Nothing,
		-- A root (Top or Pip), and its controls below it.
		BuildInstanceForControl = function(_, _, instance, parent)
			local top = NewControl("Top", parent);
			instance.Top, instance.Pip = top, top;
			setmetatable(instance, { __index = function(t, k)
				if type(k) ~= "string" or k:find("^m_") or k:find("^On") then return nil; end
				local c = NewControl(k, top);
				rawset(t, k, c);
				return c;
			end });
		end,
	};
	env.Options = { GetAppOption = Nothing };
	env.UI = Any(function(name) return name:find("^GetColor") and function() return 0; end or Nothing; end);
	env.UIManager = { GetScreenSizeVal = function() return 1920, 1080; end };
	env.IconManager = { FindIconAtlas = Nothing };
	env.Locale = { Lookup = function(s) return s; end, ToUpper = function(s) return s; end };
	env.Events = Any(function() return { Add = Nothing, Remove = Nothing }; end);
	env.LuaEvents = env.Events;
	env.NotificationTypes = Any(function(name) return name; end);
	env.NotificationGroups = { NONE = 0 };
	env.EndTurnBlockingTypes = { NO_ENDTURN_BLOCKING = 0 };
	env.PlayerConfigurations = Any(function() return { IsAlive = function() return true; end }; end);
	env.Game = { GetLocalPlayer = function() return m.player; end };
	env.NotificationManager = {
		Find = function(playerID, id)
			local n = m.list[id];
			return n ~= nil and n.player == playerID and n or nil;
		end,
		Dismiss = function(_, id) m.Dismiss(id); end,
		-- As in GameCore: the refresh, then every notification of the player again.
		RestoreVisualState = function(playerID)
			table.insert(m.queue, { "OnNotificationRefreshRequested" });
			for id = 1, m.nextID do
				if m.list[id] ~= nil and m.list[id].player == playerID then
					table.insert(m.queue, { "OnNotificationAdded", playerID, id });
				end
			end
		end,
	};

	local note = {};
	note.__index = note;
	function note:GetID() return self.id; end
	function note:GetPlayerID() return self.player; end
	function note:GetTypeName() return self.typeName; end
	function note:GetType() return self.typeName; end
	function note:GetGroup() return 0; end
	function note:GetIconName() return "ICON"; end
	function note:GetMessage() return "message"; end
	function note:GetSummary() return "summary"; end
	function note:GetEndTurnBlocking() return 0; end
	function note:GetCount() return 1; end
	function note:IsAutoNotify() return false; end
	function note:IsIconDisplayable() return true; end
	function note:IsValidForPhase() return true; end
	function note:IsVisibleInUI() return true; end
	function note:CanUserDismiss() return true; end

	assert(load(manager, "@InstanceManager.lua", "t", env))();
	local text = panel;
	if withFix then text = text .. "\n" .. BLOCK; end
	if withButton then
		local joker = 'include("NotificationPanel_", true);';
		local _, at = text:find(joker, 1, true);
		text = text:sub(1, at) .. "\n" .. BUTTON .. text:sub(at + 1);
	end
	assert(load(text, "@NotificationPanel.lua", "t", env))();
	env.LateInitialize();

	function m.Pump()
		while #m.queue > 0 do
			local e = table.remove(m.queue, 1);
			env[e[1]](e[2], e[3]);
		end
	end
	function m.Add(typeName, count)
		for _ = 1, count or 1 do
			local id = m.nextID;
			m.nextID = id + 1;
			m.list[id] = setmetatable({ id = id, player = m.player, typeName = typeName }, note);
			table.insert(m.queue, { "OnNotificationAdded", m.player, id });
		end
		m.Pump();
	end
	function m.Dismiss(id)
		table.insert(m.queue, { "OnNotificationDismissed", m.list[id].player, id });
		m.list[id] = nil;
	end
	function m.Refresh()
		env.NotificationManager.RestoreVisualState(m.player);
		m.Pump();
	end
	function m.ChangePlayer(player)
		m.player = player;
		env.OnLocalPlayerChanged();
		m.Pump();
	end
	-- Each notification of the player is in the panel, on a living and visible control.
	function m.Shown()
		for id, n in pairs(m.list) do
			if n.player == m.player then
				local entry = env.GetNotificationEntry(n.player, id);
				if entry == nil or entry.m_Instance == nil or Dead(entry.m_Instance.Top) or entry.m_Instance.Top.hidden then
					return false;
				end
			end
		end
		return true;
	end
	function m.Clean() return #m.usedDead == 0; end
	-- Is anything left in the panel for this notification?
	function m.Has(player, id) return env.GetNotificationEntry(player, id) ~= nil; end
	m.env = env;
	return m;
end

local function First(m)
	return m.usedDead[1] and " (first use of a destroyed control: " .. m.usedDead[1] .. ")" or "";
end

local function Scenarios(what, manager, panel, withButton)
	-- The bug itself, so that the test cannot pass on a panel that does not have it.
	local raw = NewGame(manager, panel, withButton, false);
	raw.Add("WONDER", 2);
	raw.Refresh();
	local hang = false;
	for _, use in ipairs(raw.usedDead) do hang = hang or use == "LeftArrow:RegisterCallback"; end
	Check(hang, what .. ": without the block, 2 stacked and a refresh register a callback on a destroyed control");

	for count = 1, 9 do
		local m = NewGame(manager, panel, withButton, true);
		local function Fill()
			m.Add("WONDER", count);
			m.Add("CAMP", 1);
			m.Add("SPY", 3);
		end
		Fill();
		m.env.ClearNotifications();
		local left = false;
		for id in pairs(m.list) do left = left or m.Has(0, id); end
		Check(not left, what .. ": stack of " .. count .. ", panel really emptied");
		m = NewGame(manager, panel, withButton, true);
		Fill();
		m.Refresh();
		m.Add("WONDER", 1);
		Check(m.Clean() and m.Shown(), what .. ": stack of " .. count .. ", refresh, one more" .. First(m));
	end

	local m = NewGame(manager, panel, withButton, true);
	m.Add("WONDER", 8);
	m.ChangePlayer(1);
	m.Add("CAMP", 5);
	Check(m.Clean() and m.Shown() and not m.Has(0, 1), what .. ": other player, nothing of the first one left" .. First(m));
	m.ChangePlayer(0);
	Check(m.Clean() and m.Shown(), what .. ": back to the first player" .. First(m));
	for id = 1, 8 do m.Dismiss(id); end
	m.Pump();
	Check(m.Clean() and not m.Has(0, 8), what .. ": dismissed one by one" .. First(m));
	Check(#m.printed == 0, what .. ": nothing printed " .. tostring(m.printed[1] or ""));
end

Scenarios("stand-in", MANAGER, PANEL, false);
Scenarios("stand-in with the button", MANAGER, PANEL, true);

-- The button: there with a notification, hidden without, back after a refresh.
do
	local m = NewGame(MANAGER, PANEL, true, true);
	local function Buttons()
		local n = 0;
		for _, c in ipairs(m.env.Controls.ScrollStack.children) do
			if not c.dead and not c.hidden then n = n + 1; end
		end
		return n;
	end
	m.Add("WONDER", 2);
	Check(Buttons() == 2, "button: one notification and the button");
	m.Refresh();
	Check(Buttons() == 2 and m.Clean(), "button: both again after a refresh" .. First(m));
	m.Dismiss(1);
	m.Dismiss(2);
	m.Pump();
	Check(Buttons() == 0, "button: hidden without notifications");
	m.Add("CAMP", 1);
	Check(Buttons() == 2 and m.Clean(), "button: back with the next one" .. First(m));
end

-- Loaded twice, and in a panel without the expected names: nothing changes.
do
	local m = NewGame(MANAGER, PANEL, false, true);
	local wrapped = m.env.ClearNotifications;
	assert(load(BLOCK, "@block", "t", m.env))();
	Check(m.env.ClearNotifications == wrapped, "not wrapped twice");
	local odd = setmetatable({}, { __index = _G });
	odd.print = function(s) odd.printed = s; end;
	local own = function() end;
	odd.ClearNotifications = own;
	assert(load(BLOCK, "@block", "t", odd))();
	Check(odd.ClearNotifications == own and odd.printed == nil, "panel without m_notifications: unchanged, no error");
end

-- ---------------------------------------------------------------------------
-- 2. The installed game.
local function StripTypes(text)
	for _, t in ipairs({ "table", "number", "string", "boolean", "object", "userdata", "ifunction", "function", "NotificationType", "NotificationHandler", "NotificationGroupType" }) do
		text = text:gsub("([%w_%)%]])%s*:%s*" .. t .. "%f[^%w_(]", "%1");
	end
	-- HavokScript structures become plain tables.
	text = text:gsub("\nhstructure.-\nend", "\n");
	return (text:gsub("hmake%s+%w+", ""));
end

local folders = { arg[1] or [[C:\Program Files (x86)\Steam\steamapps\common\Sid Meier's Civilization VI]] };
if arg[1] == nil and os.getenv("HOME") then
	table.insert(folders, os.getenv("HOME") .. "/Library/Application Support/Steam/steamapps/common/Sid Meier's Civilization VI/Civ6.app/Contents/Assets");
end
local found = false;
for _, folder in ipairs(folders) do
	local okPanel, panel = pcall(ReadFile, folder .. "/Base/Assets/UI/Panels/NotificationPanel.lua");
	local okManager, manager = pcall(ReadFile, folder .. "/Base/Assets/UI/InstanceManager.lua");
	if okPanel and okManager and not found then
		found = true;
		panel, manager = StripTypes(panel), StripTypes(manager);
		Scenarios("game", manager, panel, false);
		Scenarios("game with the button", manager, panel, true);
	end
end
if not found then print("NotificationPanel.lua of the game not found, part 2 skipped"); end

if failures > 0 then
	print(failures .. " échec(s)");
	os.exit(1);
end
print("tout est bon");
