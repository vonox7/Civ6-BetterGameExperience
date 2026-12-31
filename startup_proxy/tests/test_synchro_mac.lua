-- Out-of-game test of the sync level on macOS: the natives and the shim of src/synchro_commune.rs, read
-- from the Rust source, with src/salon.lua in the lobby then src/partie.lua in game.
--   lua startup_proxy/tests/test_synchro_mac.lua
-- The macOS natives return a string; the shim gives salon.lua and partie.lua the function they call on
-- Windows. Without it they announce no level and say nothing.
local function ReadFile(path)
	local f = assert(io.open(path, "rb"));
	local s = f:read("a");
	f:close();
	return (s:gsub("\r\n", "\n"));
end

local dir = (arg and arg[0] or ""):match("^(.*)[/\\]") or ".";
local TEXTS = ReadFile(dir .. "/../../textes/bgd_textes.lua") .. ReadFile(dir .. "/../../textes/bgd_texte.lua");
local LOBBY = TEXTS .. ReadFile(dir .. "/../src/salon.lua");
local GAME = TEXTS .. ReadFile(dir .. "/../src/partie.lua");
local RUST = ReadFile(dir .. "/../src/synchro_commune.rs");
local SCRIPTS = ReadFile(dir .. "/../src/macos_salon.rs");

local failures = 0;
local function Expect(name, ok)
	print((ok and "ok      " or "FAIL    ") .. name);
	if not ok then failures = failures + 1; end
end

local LEVEL = assert(RUST:match("const NIVEAU_SYNCHRO: u32 = (%d+);"), "level not found");
local SHIM = assert(RUST:match('const CALE: &str = r#"(.-)"#;'), "shim not found");
-- Rust function -> the name it has in Lua.
local NAMES = {};
for f, name in assert(RUST:match("const NATIVES: .-=(.-);\n"), "natives not found"):gmatch('%(([%w_]+), "([%w_]+)\\0"%)') do
	NAMES[f] = name;
end
Expect("both natives have a name", NAMES.mac_niveau ~= nil and NAMES.mac_fixer ~= nil);
for script, list in pairs({ staging_lua = "NATIVES_SALON", partie_lua = "NATIVES_PARTIE" }) do
	local body = assert(SCRIPTS:match("\npub unsafe fn " .. script .. "%b()[^{]*(%b{})"), script);
	local natives = assert(SCRIPTS:match("\nconst " .. list .. ": .-= (%b[]);"), list);
	Expect(script .. " has the natives and the shim", body:find("&" .. list, 1, true) ~= nil
		and body:find("super::synchro_commune::CALE", 1, true) ~= nil
		and natives:find("super::synchro_commune::NATIVES[0]", 1, true) ~= nil
		and natives:find("super::synchro_commune::NATIVES[1]", 1, true) ~= nil);
end

-- Machines of one lobby, the host first (id 0), each with its own copy of the player configurations.
-- `mac`: the natives of synchro_commune.rs and its shim, else the Windows natives; `off`: no level.
local function NewLobby(machines)
	local lobby = { tokens = 0 };

	-- A new Lua context of machine `id`: the lobby's, then the game's.
	local function NewContext(id)
		local m = machines[id + 1];
		local handlers = {};
		local function Group()
			return setmetatable({}, { __index = function(t, name)
				local event = { Add = function(f)
					handlers[name] = handlers[name] or {};
					table.insert(handlers[name], f);
				end };
				rawset(t, name, event);
				return event;
			end });
		end
		function m.Fire(name, ...)
			for _, f in ipairs(handlers[name] or {}) do f(...); end
		end
		local env = setmetatable({
			Events = Group(), LuaEvents = Group(),
			ContextPtr = { IsHidden = function() return false; end },
			Locale = { Lookup = function(s) return s; end, GetCurrentLanguage = function() return { Type = "en_US" }; end },
			SlotStatus = { SS_TAKEN = 1, SS_OPEN = 2, SS_OBSERVER = 3 },
			ChatTargetTypes = { CHATTARGET_ALL = -1, CHATTARGET_PLAYER = -3 },
			GameConfiguration = {
				GetValue = function() end,
				IsNetworkMultiplayer = function() return true; end,
				IsHotseat = function() return false; end,
				IsPlayByCloud = function() return false; end,
				GetMultiplayerPlayerIDs = function()
					local ids = {};
					for k = 1, #machines do ids[k] = k - 1; end
					return ids;
				end,
			},
			PlayerConfigurations = setmetatable({}, { __index = function(_, player)
				local values = m.values[player];
				return values and {
					-- As the game does: an empty string reads back as nil.
					GetValue = function(_, k) if values[k] ~= "" then return values[k]; end end,
					SetValue = function(_, k, v) assert(player == id); values[k] = v; end,
					IsHuman = function() return true; end,
					GetSlotStatus = function() return 1; end,
					GetPlayerName = function() return "Player" .. player; end,
					GetReady = function() return true; end,
				};
			end }),
			Network = {
				IsGameHost = function() return id == 0; end,
				GetGameHostPlayerID = function() return 0; end,
				GetLocalPlayerID = function() return id; end,
				IsPlayerConnected = function() return true; end,
				SendChat = function() end,
				BroadcastPlayerInfo = function()
					m.sent = (m.sent or 0) + 1;
					assert(m.sent < 100, "published in a loop");
					for _, other in ipairs(machines) do
						if other ~= m then
							other.values[id] = {};
							for k, v in pairs(m.values[id]) do other.values[id][k] = v; end
						end
					end
					for _, other in ipairs(machines) do other.Fire("PlayerInfoChanged", id); end
				end,
			},
			StartLaunchCountdown = function() end,
			Civ6Proxy_Version = function() return "1.0.0"; end,
			Civ6Proxy_VersionInstallee = function() return "1.0.0"; end,
			Civ6Proxy_Jeton = function() lobby.tokens = lobby.tokens + 1; return "t" .. lobby.tokens; end,
			-- An error in the lobby's block is only logged.
			Civ6Proxy_Journal = function(t) assert(not t:find("^salon : erreur"), t); end,
			Civ6Proxy_FixerPol = function(on) m.pol = on; end,
			Civ6Proxy_PolActifs = function() return m.pol; end,
			Civ6Proxy_NiveauDeparts = function() return 1; end,
			Civ6Proxy_FixerDeparts = function(on) m.drops = on; end,
			Civ6Proxy_DepartsActifs = function() return m.drops; end,
		}, { __index = _G });
		-- As synchro_commune.rs reads its argument: a number, or its text.
		local function Set(player) m.host = tonumber(tostring(player)); end
		if m.mac then
			env[NAMES.mac_niveau] = function() return m.off and "" or LEVEL; end
			env[NAMES.mac_fixer] = Set;
		else
			env.Civ6Proxy_NiveauSynchro = function() if not m.off then return tonumber(LEVEL); end end
			env.Civ6Proxy_FixerSynchro = Set;
		end
		return env;
	end

	local function Run(id, script, name)
		local m = machines[id + 1];
		m.env = NewContext(id);
		assert(load((m.mac and SHIM or "") .. script, "=" .. name, "t", m.env))();
	end

	for id, m in ipairs(machines) do
		m.values = {};
		for k = 1, #machines do m.values[k - 1] = {}; end
		m.Fire = function() end;
	end
	for id = 0, #machines - 1 do Run(id, LOBBY, "salon.lua"); end
	for id = 0, #machines - 1 do
		machines[id + 1].Fire(id == 0 and "HostGame_ShowStagingRoom" or "JoiningRoom_ShowStagingRoom");
	end

	-- What machine `seen_by` reads of player `id`'s level.
	function lobby.Announced(id, seen_by)
		local values = machines[seen_by + 1].values[id];
		local level, token = tostring(values.BGD_SYNCHRO):match("^(%d+)#(.+)$");
		return level ~= nil and token == tostring(values.BGD_VERSION):match("#(.+)$") and level or nil;
	end
	-- The launch, then in game: the host each machine recognises, -1 without one.
	function lobby.StartGame()
		for _, m in ipairs(machines) do m.env.StartLaunchCountdown(); end
		for id = 0, #machines - 1 do
			machines[id + 1].host = nil;
			Run(id, GAME, "partie.lua");
		end
	end
	return lobby;
end

for _, case in ipairs({
	{ "Mac host, Mac client", true, true }, { "Windows host, Mac client", false, true }, { "Mac host, Windows client", true, false },
}) do
	local host, client = { mac = case[2] }, { mac = case[3] };
	local lobby = NewLobby({ host, client });
	Expect(case[1] .. ": the host announces level " .. LEVEL, lobby.Announced(0, 1) == LEVEL);
	Expect(case[1] .. ": so does the client", lobby.Announced(1, 0) == LEVEL);
	Expect(case[1] .. ": off in the lobby", host.host == -1 and client.host == -1);
	lobby.StartGame();
	Expect(case[1] .. ": in game, the client recognises the host", client.host == 0);
	Expect(case[1] .. ": the host recognises nobody", host.host == -1);
end

-- A Mac without the level (setting off, unknown exe): its native returns "", it announces nothing.
do
	local host, client = { mac = true, off = true }, { mac = true };
	local lobby = NewLobby({ host, client });
	Expect("no level on the host: not announced", host.values[0].BGD_VERSION ~= nil and (host.values[0].BGD_SYNCHRO or "") == "");
	lobby.StartGame();
	Expect("no level on the host: the client stays off", client.host == -1);
	host, client = { mac = true }, { mac = true, off = true };
	NewLobby({ host, client }).StartGame();
	Expect("no level on the client: it stays off", client.host == -1);
end

print(failures == 0 and "all passed" or (failures .. " failure(s)"));
os.exit(failures == 0 and 0 or 1);
