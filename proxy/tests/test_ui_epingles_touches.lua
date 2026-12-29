-- Test hors jeu de src/ui_epingles_touches.lua, dans un environnement qui imite l'interface de Civ6 :
--   lua proxy/tests/test_ui_epingles_touches.lua
-- On charge comme le proxy (`patch_epingles`) : texte de MapPinManager.lua, puis le bloc.

local dir = arg[0]:match("^(.*)[/\\]") or ".";
local f = assert(io.open(dir .. "/../src/ui_epingles_touches.lua", "rb"));
local BLOCK = f:read("a");
f:close();

local failures = 0;
local function Check(label, ok)
	print((ok and "ok    " or "ECHEC ") .. label);
	if not ok then failures = failures + 1; end
end

local KEY_DOWN, KEY_UP, MOUSE_MOVE = 1, 2, 3;
local Keys = { A = 65, D = 68, S = 83, X = 88 };
local PLACE_MAP_PIN, SELECTION = 7, 0;

-- Une partie : épingles du joueur local, compteurs des effets observables.
local function NewGame()
	local g = {
		pins = { [0] = { x = 3, y = 4 }, [1] = { x = 9, y = 9 } },
		broadcasts = 0, sounds = {}, popups = {}, printed = {},
		hidden = false, context = 0x0010, hover = nil, cursor = { 3, 4 },
		mode = SELECTION, handler = nil, handlers = 0, modeHandlers = {},
	};
	local pinMethods = {
		GetHexX = function(self) return self.d.x; end,
		GetHexY = function(self) return self.d.y; end,
		GetID = function(self) return self.id; end,
	};
	local cfg = {
		GetMapPins = function()
			local t = {};
			for id, d in pairs(g.pins) do t[id] = setmetatable({ id = id, d = d }, { __index = pinMethods }); end
			return t;
		end,
		GetMapPin = function() error("GetMapPin crée une épingle : ne pas l'appeler"); end,
		DeleteMapPin = function(_, id) g.pins[id] = nil; end,
	};
	local env = setmetatable({}, { __index = _G });
	env.print = function(s) g.printed[#g.printed + 1] = s; end
	env.Controls = { MapPinFlags = {
		SetHide = function(_, h) g.hidden = h; end,
		IsHidden = function() return g.hidden; end,
	} };
	env.KeyEvents = { KeyDown = KEY_DOWN, KeyUp = KEY_UP };
	env.Keys = Keys;
	-- Pas d'InputContext : MapPinManager.lua n'inclut pas InputSupport.lua.
	env.Input = { GetActiveContext = function() return g.context; end };
	env.InterfaceModeTypes = { PLACE_MAP_PIN = PLACE_MAP_PIN, SELECTION = SELECTION };
	-- Drapeaux de MapPinManager.lua : g.hover est l'épingle dont le drapeau est sous la souris.
	env.GetMapPinFlag = function(playerID, pinID)
		if playerID == 0 and g.pins[pinID] ~= nil then
			return { m_Instance = { NormalButton = { HasMouseOver = function() return g.hover == pinID; end } } };
		end
	end
	env.UI = {
		GetCursorPlotCoord = function() return g.cursor[1], g.cursor[2]; end,
		GetInterfaceMode = function() return g.mode; end,
		PlaySound = function(s) g.sounds[#g.sounds + 1] = s; end,
	};
	env.Map = { GetPlot = function(x, y) if x >= 0 and y >= 0 then return {}; end end };
	env.Game = { GetLocalPlayer = function() return 0; end };
	env.PlayerConfigurations = { [0] = cfg };
	env.Network = { BroadcastPlayerInfo = function() g.broadcasts = g.broadcasts + 1; end };
	env.LuaEvents = { MapPinPopup_RequestMapPin = function(x, y) g.popups[#g.popups + 1] = { x, y }; end };
	env.Events = { InterfaceModeChanged = { Add = function(h) g.modeHandlers[#g.modeHandlers + 1] = h; end } };
	env.ContextPtr = { SetInputHandler = function(_, h) g.handler = h; g.handlers = g.handlers + 1; end };
	g.env = env;
	g.Load = function() assert(load("-- MapPinManager.lua\r\n" .. BLOCK, "=mappinmanager.lua", "t", env))(); end
	-- Une touche relâchée (ou un autre message) avec ses modificateurs : ce que rend le gestionnaire.
	g.Input = function(msg, key, mods)
		mods = mods or {};
		return g.handler({
			GetMessageType = function() return msg; end,
			GetKey = function() return key; end,
			IsShiftDown = function() return mods.shift == true; end,
			IsControlDown = function() return mods.ctrl == true; end,
			IsAltDown = function() return mods.alt == true; end,
		});
	end
	g.Shift = function(key) return g.Input(KEY_UP, key, { shift = true }); end
	g.SetMode = function(mode) g.mode = mode; for _, h in ipairs(g.modeHandlers) do h(SELECTION, mode); end end
	return g;
end

-- Pose, une seule fois même si le fichier de base est inclus puis le mod chargé.
do
	local g = NewGame();
	g.Load();
	g.Load();
	Check("gestionnaire posé une fois", g.handlers == 1 and #g.modeHandlers == 1);
	Check("ligne EpinglesTouches actif", g.printed[1] == "EpinglesTouches\tactif" and #g.printed == 1);
end

-- Ce qui n'est pas un raccourci passe.
do
	local g = NewGame();
	g.Load();
	Check("mouvement de souris ignoré", g.Input(MOUSE_MOVE) == false);
	Check("touche enfoncée ignorée", g.Input(KEY_DOWN, Keys.A, { shift = true }) == false and #g.popups == 0);
	Check("A seul ignoré", g.Input(KEY_UP, Keys.A) == false and #g.popups == 0);
	Check("Ctrl+Maj+A ignoré", g.Input(KEY_UP, Keys.A, { shift = true, ctrl = true }) == false);
	Check("Alt+Maj+D ignoré", g.Input(KEY_UP, Keys.D, { shift = true, alt = true }) == false and g.pins[0] ~= nil);
	Check("Maj+X ignoré", g.Shift(Keys.X) == false);
	g.context = 0x0100; -- InputContext.Popup
	Check("hors de la carte (popup, chat) : rien", g.Shift(Keys.A) == false and g.Shift(Keys.S) == false
		and #g.popups == 0 and g.hidden == false);
end

-- Maj+A : la fenêtre du jeu sur la case du curseur, aucun envoi.
do
	local g = NewGame();
	g.Load();
	g.cursor = { 5, 6 };
	Check("Maj+A ouvre la fenêtre", g.Shift(Keys.A) == true and #g.popups == 1
		and g.popups[1][1] == 5 and g.popups[1][2] == 6 and g.broadcasts == 0);
	g.hover = 1;
	Check("Maj+A sur un drapeau : la case de l'épingle", g.Shift(Keys.A) == true and #g.popups == 2
		and g.popups[2][1] == 9 and g.popups[2][2] == 9);
	g.hover, g.cursor = nil, { -1, -1 };
	Check("Maj+A hors de la carte : rien", g.Shift(Keys.A) == false and #g.popups == 2);
end

-- Maj+D : l'épingle du joueur sous le curseur, un envoi ; rien sur une case vide.
do
	local g = NewGame();
	g.Load();
	Check("Maj+D supprime l'épingle", g.Shift(Keys.D) == true and g.pins[0] == nil and g.pins[1] ~= nil
		and g.broadcasts == 1 and g.sounds[1] == "Map_Pin_Remove");
	Check("Maj+D sur une case vide : aucun envoi", g.Shift(Keys.D) == true and g.broadcasts == 1 and #g.sounds == 1);
	-- Le drapeau est dessiné au-dessus de sa case : le curseur est sur une autre case.
	g.hover, g.cursor = 1, { 9, 8 };
	Check("Maj+D sur le drapeau supprime l'épingle", g.Shift(Keys.D) == true and g.pins[1] == nil
		and g.broadcasts == 2);
end

-- Sans GetMapPinFlag (fichier hôte d'un mod) : la case du curseur seule.
do
	local g = NewGame();
	g.env.GetMapPinFlag = nil;
	g.Load();
	Check("sans GetMapPinFlag : Maj+D sur la case", g.Shift(Keys.D) == true and g.pins[0] == nil
		and g.broadcasts == 1);
end

-- Maj+S : cache et montre, sans envoi ; Maj+D ne supprime rien d'invisible ; Maj+A et la pose
-- depuis la liste remontrent les épingles.
do
	local g = NewGame();
	g.Load();
	Check("Maj+S cache", g.Shift(Keys.S) == true and g.hidden == true and g.broadcasts == 0);
	Check("Maj+D épingles cachées : rien", g.Shift(Keys.D) == true and g.pins[0] ~= nil and g.broadcasts == 0);
	Check("Maj+S montre", g.Shift(Keys.S) == true and g.hidden == false);
	g.Shift(Keys.S);
	Check("Maj+A montre les épingles", g.Shift(Keys.A) == true and g.hidden == false);
	g.Shift(Keys.S);
	g.SetMode(SELECTION);
	Check("autre mode : toujours cachées", g.hidden == true);
	g.SetMode(PLACE_MAP_PIN);
	Check("pose d'une épingle : montrées", g.hidden == false);
	g.hover = 0;
	Check("Maj+S marche aussi sur un drapeau", g.Shift(Keys.S) == true and g.hidden == true);
	Check("Maj+D épingles cachées, sur un drapeau : rien", g.Shift(Keys.D) == true and g.pins[0] ~= nil);
end

-- Un échec laisse le script hôte intact.
do
	local g = NewGame();
	g.env.Controls = {};
	local ok = pcall(g.Load);
	Check("sans MapPinFlags : ligne d'échec, pas d'erreur", ok and g.handler == nil
		and g.printed[1]:find("EpinglesTouches\techec", 1, true) == 1);
end

if failures > 0 then
	error(failures .. " échec(s)");
end
print("tout est bon");
