-- Test hors jeu de src/ui_epingles_fenetre.lua, dans un environnement qui imite l'interface de Civ6 :
--   lua proxy/tests/test_ui_epingles_fenetre.lua
-- On charge comme le proxy (`patch_epingles_fenetre`) : un MapPinPopup.lua réduit, la ligne du
-- double clic, puis le bloc, dans un même morceau, pour que le bloc lise les locales du fichier.

local dir = arg[0]:match("^(.*)[/\\]") or ".";
local f = assert(io.open(dir .. "/../src/ui_epingles_fenetre.lua", "rb"));
local BLOCK = f:read("a");
f:close();

local failures = 0;
local function Check(label, ok)
	print((ok and "ok    " or "ECHEC ") .. label);
	if not ok then failures = failures + 1; end
end

-- Ce que le bloc utilise de MapPinPopup.lua, comme dans le jeu.
local POPUP = [[
local g_iconOptionEntries = {};
local g_desiredIconName = "";
function PopulateIconOptions()
	g_iconOptionEntries = {};
	for j = 1, 2 do
		g_iconOptionEntries[j] = {};
		for i = 1, 3 do
			g_iconOptionEntries[j][i] = { IconName = "ICON_" .. j .. "_" .. i, Instance = { IconOptionButton = NewButton() } };
		end
	end
	Game.populated = Game.populated + 1;
end
function OnIconOption(index, section)
	g_desiredIconName = g_iconOptionEntries[section][index].IconName;
end
function OnOk()
	if not ContextPtr:IsHidden() then
		Game.saved[#Game.saved + 1] = g_desiredIconName;
		ContextPtr.hidden = true;
	end
end
function KeyHandler(key)
	if key == Keys.VK_ESCAPE then ContextPtr.hidden = true; Game.cancelled = true; return true; end
	return false;
end
PopulateIconOptions();
]];

local function NewGame(doubleClic)
	if doubleClic == nil then doubleClic = true; end
	local g = { buttons = {}, printed = {}, focus = true };
	local env = setmetatable({}, { __index = _G });
	env.print = function(s) g.printed[#g.printed + 1] = s; end
	env.Mouse = { eLClick = 1, eLDblClick = 2 };
	env.Keys = { VK_RETURN = 13, VK_ESCAPE = 27, A = 65 };
	env.Game = { populated = 0, saved = {}, cancelled = false };
	env.ContextPtr = {
		hidden = false,
		IsHidden = function(self) return self.hidden; end,
		SetHideHandler = function(self, fn) self.onHide = fn; end,
	};
	env.Controls = { PinName = { DropFocus = function() g.focus = false; end } };
	env.NewButton = function()
		local b = { callbacks = {} };
		b.RegisterCallback = function(self, ev, fn) self.callbacks[ev] = fn; end
		g.buttons[#g.buttons + 1] = b;
		return b;
	end
	g.env = env;
	g.Load = function(text)
		text = text or (POPUP .. "\r\nlocal EpinglesFenetre_DoubleClic = " .. tostring(doubleClic) .. ";\r\n" .. BLOCK);
		assert(load(text, "=mappinpopup.lua", "t", env))();
	end
	-- Le bouton de l'icône `index` de la section `section`, dans les instances les plus récentes.
	g.Button = function(section, index) return g.buttons[#g.buttons - 6 + (section - 1) * 3 + index]; end
	return g;
end

-- Pose.
do
	local g = NewGame();
	g.Load();
	Check("ligne EpinglesFenetre actif", g.printed[1] == "EpinglesFenetre\tactif");
	local all = true;
	for _, b in ipairs(g.buttons) do all = all and type(b.callbacks[2]) == "function"; end
	Check("double clic posé sur chaque icône", #g.buttons == 6 and all);
end

-- Fenêtre masquée : la zone du nom rend le clavier.
do
	local g = NewGame();
	g.Load();
	Check("gestionnaire de masquage posé", type(g.env.ContextPtr.onHide) == "function" and g.focus == true);
	g.env.ContextPtr.onHide();
	Check("masquée : zone du nom sans le clavier", g.focus == false);
end

-- Double clic : l'icône choisie et validée, une seule fois.
do
	local g = NewGame();
	g.Load();
	g.Button(2, 3).callbacks[2]();
	Check("double clic : icône choisie et validée", #g.env.Game.saved == 1 and g.env.Game.saved[1] == "ICON_2_3"
		and g.env.ContextPtr.hidden == true);
	g.Button(1, 1).callbacks[2]();
	Check("double clic fenêtre fermée : rien", #g.env.Game.saved == 1);
end

-- Icônes reconstruites (changement de joueur local) : double clic reposé.
do
	local g = NewGame();
	g.Load();
	g.env.PopulateIconOptions();
	Check("double clic reposé après reconstruction", g.env.Game.populated == 2 and #g.buttons == 12
		and type(g.Button(1, 2).callbacks[2]) == "function");
	g.Button(1, 2).callbacks[2]();
	Check("double clic sur une icône reconstruite", g.env.Game.saved[1] == "ICON_1_2");
end

-- Entrée valide et s'arrête là ; Échap et les autres touches comme avant.
do
	local g = NewGame();
	g.Load();
	Check("autre touche : passe", g.env.KeyHandler(g.env.Keys.A) == false and #g.env.Game.saved == 0);
	Check("Entrée : validée et gardée", g.env.KeyHandler(g.env.Keys.VK_RETURN) == true and #g.env.Game.saved == 1);
	g.env.ContextPtr.hidden = false;
	Check("Échap : annule comme avant", g.env.KeyHandler(g.env.Keys.VK_ESCAPE) == true and g.env.Game.cancelled
		and #g.env.Game.saved == 1);
end

-- Sans ui_epingles_touches : pas de double clic, Entrée et le clavier corrigés quand même.
do
	local g = NewGame(false);
	g.Load();
	local none = true;
	for _, b in ipairs(g.buttons) do none = none and b.callbacks[2] == nil; end
	Check("sans le réglage : pas de double clic", g.printed[1] == "EpinglesFenetre\tactif" and none);
	Check("sans le réglage : Entrée valide", g.env.KeyHandler(g.env.Keys.VK_RETURN) == true and #g.env.Game.saved == 1);
	g.env.ContextPtr.onHide();
	Check("sans le réglage : clavier rendu", g.focus == false);
end

-- Fichier inattendu : ligne d'échec, fenêtre intacte.
do
	local g = NewGame();
	g.Load("function OnOk() end\r\n" .. BLOCK);
	Check("sans les icônes : ligne d'échec", g.printed[1]:find("EpinglesFenetre\techec", 1, true) == 1);
end

if failures > 0 then
	error(failures .. " échec(s)");
end
print("tout est bon");
