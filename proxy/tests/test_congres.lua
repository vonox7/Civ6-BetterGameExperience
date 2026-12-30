-- Test hors jeu des blocs du congrès, sur les vrais fichiers du jeu :
--   lua proxy/tests/test_congres.lua [WorldCongress.lua] [WorldCongressPopup.lua]
-- On patche comme le proxy, puis on exécute avec des bouchons du jeu :
-- - src/ui_congres_cibles.lua et src/ui_congres.lua : un spectateur (LEADER_SPECTATOR) et un votant,
--   correctifs POL actifs ou non ; liste des luxes recalculée si POL ;
-- - src/ui_congres_vote.lua : retour au vote et faveur ;
-- - src/ui_congres_attente.lua : bouton de retour au vote de l'écran d'attente, joueurs absents ;
-- - src/ui_congres_intro.lua : intro une seule fois par tour et par session.

local dir = arg[0]:match("^(.*)[/\\]") or ".";
local function ReadFile(path)
	local f = assert(io.open(path, "rb"));
	local s = f:read("a");
	f:close();
	return s;
end
local GAME = [[C:\Program Files (x86)\Steam\steamapps\common\Sid Meier's Civilization VI\DLC\Expansion2\]];
local CONGRESS_PATH = arg[1] or (GAME .. [[Scripts\WorldCongress.lua]]);
local POPUP_PATH = arg[2] or (GAME .. [[UI\Additions\WorldCongressPopup.lua]]);
-- Sans les fichiers du jeu (CI, autre machine), le test est sauté.
for _, path in ipairs({ CONGRESS_PATH, POPUP_PATH }) do
	if not pcall(ReadFile, path) then
		print("fichier du jeu introuvable (" .. path .. "), test sauté");
		return;
	end
end

-- HavokScript accepte des annotations de type que Lua 5.4 refuse : on les retire.
local function Strip(text)
	for _, t in ipairs({ "table", "number", "string", "boolean", "object", "userdata", "ifunction", "function" }) do
		text = text:gsub("([%w_%)%]])%s*:%s*" .. t .. "%f[^%w_(]", "%1");
	end
	return text;
end

local failures = 0;
local function Check(cond, what)
	print((cond and "ok    " or "ÉCHEC ") .. what);
	if not cond then failures = failures + 1; end
end

-- Objet passe-partout : tout champ, tout appel rend un autre passe-partout.
local Magic;
local mt = {};
mt.__index = function() return Magic; end
mt.__call = function() return Magic; end
mt.__concat = function(a, b) return tostring(a == Magic and "" or a) .. tostring(b == Magic and "" or b); end
mt.__lt = function() return false; end
mt.__le = function() return false; end
Magic = setmetatable({}, mt);

local function Event()
	local e = { handlers = {} };
	function e.Add(f) table.insert(e.handlers, f); end
	function e.Remove(f)
		for i, g in ipairs(e.handlers) do
			if g == f then table.remove(e.handlers, i); return; end
		end
	end
	function e.Fire(...) for _, f in ipairs(e.handlers) do f(...); end end
	-- LuaEvents.X(…) déclenche l'événement, comme dans le jeu.
	return setmetatable(e, { __call = function(_, ...) e.Fire(...); end });
end
local function Events()
	return setmetatable({}, { __index = function(t, k) local e = Event(); rawset(t, k, e); return e; end });
end

-- Monde : joueur 0 votant, joueur 1 spectateur, joueur 2 votant ; tous se sont rencontrés.
local LEADERS = { [0] = "LEADER_GANDHI", [1] = "LEADER_SPECTATOR", [2] = "LEADER_CLEOPATRA" };
local function Hash(s)
	local h = 0;
	for i = 1, #s do h = (h * 31 + s:byte(i)) % 2147483647; end
	return h;
end

local function NewEnv(pol, localPlayer)
	local env = setmetatable({}, { __index = _G });
	env.Civ6RolloverProxy_Pol = function() return pol; end
	env.GameEvents = Events();
	env.Events = Events();
	env.LuaEvents = Events();
	local players = {};
	for id = 0, 2 do
		players[id] = {
			GetID = function() return id; end,
			GetDiplomacy = function() return { HasMet = function() return true; end }; end,
			IsTurnActive = function() return env.turnActive; end,
			GetFavor = function() return 0; end,
			IsHuman = function() return true; end,
			IsAI = function() return false; end,
		};
	end
	env.Players = players;
	env.PlayerManager = { GetAliveMajors = function() return { players[0], players[1], players[2] }; end };
	env.PlayerConfigurations = {};
	for id = 0, 2 do
		env.PlayerConfigurations[id] = { GetLeaderTypeName = function() return LEADERS[id]; end, IsAlive = function() return true; end };
	end
	env.DB = { MakeHash = Hash };
	env.segment = Hash("TURNSEG_WORLDCONGRESS_1");
	env.turnActive = true;
	env.ops = {};
	env.Game = {
		GetLocalPlayer = function() return localPlayer; end,
		GetCurrentTurnSegment = function() return env.segment; end,
		GetCurrentGameTurn = function() return 100; end,
		GetWorldCongress = function() return Magic; end,
	};
	env.UI = setmetatable({
		RequestPlayerOperation = function(_, op) table.insert(env.ops, "op:" .. tostring(op)); end,
		RequestAction = function(a) table.insert(env.ops, "action:" .. tostring(a)); end,
	}, { __index = function() return Magic; end });
	env.PlayerOperations = setmetatable({}, { __index = function(_, k) return k; end });
	env.ActionTypes = setmetatable({}, { __index = function(_, k) return k; end });
	env.GameConfiguration = setmetatable({ IsPaused = function() return false; end, IsHotseat = function() return false; end },
		{ __index = function() return Magic; end });
	env.GameCapabilities = { HasCapability = function() return true; end };
	env.Locale = { Lookup = function(k) return k; end, GetCurrentLanguage = function() return { Type = "fr_FR" }; end };
	env.dequeued = 0;
	env.UIManager = setmetatable({ DequeuePopup = function() env.dequeued = env.dequeued + 1; end }, { __index = function() return Magic; end });
	env.include = function() end;
	env.PlayerTypes = { NONE = -1 };
	env.table = setmetatable({ count = function(t) local n = 0; for _ in pairs(t) do n = n + 1; end return n; end },
		{ __index = table });
	return env;
end

-- ---------------------------------------------------------------------------------------------
-- Cibles des résolutions (script de gameplay).
local cibles = ReadFile(dir .. "/../src/ui_congres_cibles.lua") .. "\r\n"
	.. ReadFile(CONGRESS_PATH):gsub("PlayerManager%.GetAliveMajors%(%)", "BGD_MajorsCibles()")
		:gsub("%(cachedLuxuryResources == nil%)", "(cachedLuxuryResources == nil or BGD_LuxesARecalculer())");
local function Targets(pol, event)
	local env = NewEnv(pol, 0);
	env.GameEvents = Events();
	local chunk = assert(load(Strip(cibles), "@WorldCongress.lua", "t", env));
	chunk();
	local options = {};
	env.GameEvents[event].Fire(0, 0, options);
	return table.concat(options.ResolutionOptions or {}, ",");
end
for _, event in ipairs({ "WC_Validate_BorderControl", "WC_Validate_MigrationTreaty", "WC_Validate_ArmsControlTreaty",
	"WC_Validate_TradeTreaty", "WC_Validate_DiploVictory" }) do
	Check(Targets(1, event) == "0,2", event .. " : spectateur retiré, POL actifs (" .. Targets(1, event) .. ")");
	Check(Targets(0, event) == "0,1,2", event .. " : liste du jeu, POL coupés (" .. Targets(0, event) .. ")");
end

-- Luxes : un luxe apparu sur la carte entre deux sessions.
local function Luxes(pol)
	local env = NewEnv(pol, 0);
	env.GameEvents = Events();
	local surCarte = { [11] = 1, [12] = 0 };
	local resources = { { Hash = 11, ResourceClassType = "RESOURCECLASS_LUXURY", Frequency = 1, SeaFrequency = 0 },
		{ Hash = 12, ResourceClassType = "RESOURCECLASS_LUXURY", Frequency = 1, SeaFrequency = 0 } };
	env.GameInfo = setmetatable({ Resources = function() local i = 0; return function() i = i + 1; return resources[i]; end; end },
		{ __index = function() return nil; end });
	env.Map = { GetResourceCount = function(h) return surCarte[h] or 0; end };
	assert(load(Strip(cibles), "@WorldCongress.lua", "t", env))();
	local function Session()
		local options = {};
		env.GameEvents.WC_Validate_LuxuryBan.Fire(0, 0, options);
		return table.concat(options.ResolutionOptions or {}, ",");
	end
	local premiere = Session();
	surCarte[12] = 1;
	return premiere, Session();
end
local a, b = Luxes(1);
Check(a == "11" and b == "11,12", "luxes : recalculés à chaque session, POL actifs (" .. a .. " puis " .. b .. ")");
a, b = Luxes(0);
Check(a == "11" and b == "11", "luxes : cache du jeu, POL coupés (" .. a .. " puis " .. b .. ")");

-- ---------------------------------------------------------------------------------------------
-- Fenêtre du congrès.
local popup = ReadFile(POPUP_PATH) .. "\r\n" .. ReadFile(dir .. "/../../textes/bgd_textes.lua") .. ReadFile(dir .. "/../../textes/bgd_texte.lua")
	.. ReadFile(dir .. "/../src/ui_congres.lua");
local function NewPopup(pol, localPlayer)
	local env = NewEnv(pol, localPlayer);
	env.Controls = Magic;
	env.ContextPtr = setmetatable({ IsVisible = function() return true; end, IsHidden = function() return false; end },
		{ __index = function() return Magic; end });
	env.InstanceManager = { new = function() return setmetatable({ m_iAllocatedInstances = 1 }, mt); end };
	env.PopupDialog = { new = function() return Magic; end };
	env.Input = Magic;
	env.Mouse = Magic;
	env.InputContext = Magic;
	env.PopupPriority = Magic;
	local chunk = assert(load(Strip(popup), "@WorldCongressPopup.lua", "t", env));
	chunk();
	return env;
end

local function Votes(env)
	local data = { votes = 0, cost = 0, data = { Hash = 1 } };
	env.OnVoteResolution(1, 1, data, { [0] = 0, 0, MaxVotes = 5 }, true)();
	return data.votes;
end

-- Spectateur, POL actifs.
local spec = NewPopup(1, 1);
spec.Events.WorldCongressStage1.Fire(1);
Check(table.concat(spec.ops, " ") == "op:WORLD_CONGRESS_SUBMIT_TURN action:ACTION_ENDTURN",
	"spectateur : tour du congrès soumis à l'ouverture de la session (" .. table.concat(spec.ops, " ") .. ")");
spec.Events.LocalPlayerTurnBegin.Fire();
Check(#spec.ops == 2, "spectateur : soumis une seule fois par segment");
Check(Votes(spec) == 0, "spectateur : bouton de vote sans effet");
Check(spec.CanSubmit() == true, "spectateur : bouton de validation actif (Fermer)");
local before = spec.dequeued;
spec.Events.LocalPlayerTurnEnd.Fire();
Check(spec.dequeued == before, "spectateur : la fin de son tour ne ferme pas la fenêtre pendant le vote");
spec.segment = Hash("TURNSEG_SINGLEPHASE");
spec.Events.LocalPlayerTurnEnd.Fire();
Check(spec.dequeued == before + 1, "spectateur : hors du vote, la fin de tour ferme comme avant");

-- Votant, POL actifs : rien ne change.
local voter = NewPopup(1, 0);
voter.Events.WorldCongressStage1.Fire(0);
Check(#voter.ops == 0, "votant : pas de soumission d'office");
Check(Votes(voter) == 1, "votant : le vote compte");
local closed = voter.dequeued;
voter.Events.LocalPlayerTurnEnd.Fire();
Check(voter.dequeued == closed + 1, "votant : la fin de tour ferme la fenêtre");

-- Spectateur, POL coupés : comportement du jeu.
local off = NewPopup(0, 1);
off.Events.WorldCongressStage1.Fire(1);
Check(#off.ops == 0, "spectateur sans POL : pas de soumission d'office");
Check(Votes(off) == 1, "spectateur sans POL : le vote compte, comme dans le jeu");

-- ---------------------------------------------------------------------------------------------
-- Fenêtre du congrès : bloc du vote (ui_congres_vote.lua), ajouté après celui des spectateurs.
local popupVote = popup .. "\r\n" .. ReadFile(dir .. "/../src/ui_congres_vote.lua");
local function NewVoter()
	local env = NewEnv(1, 0);
	env.alloues = 1;
	env.resolutions = { Stage = 1, [1] = { Type = "WC_RES_X", FavoredPlayerIDs = {}, DisfavoredPlayerIDs = {}, PossibleTargets = {} } };
	env.favor = 100;
	env.lookups = {};
	env.hidden = 0;
	env.Locale = { Lookup = function(k, a) env.lookups[k] = a; return k; end, ToUpper = function(s) return s; end,
		GetCurrentLanguage = function() return { Type = "fr_FR" }; end };
	env.Players[0].GetFavor = function() return env.favor; end
	env.Game.GetWorldCongress = function()
		return setmetatable({
			GetResolutions = function() return env.resolutions; end,
			GetVotesandFavorCost = function() return { [0] = 0, 10, 30, 60, 100, MaxVotes = 5 }; end,
		}, mt);
	end
	env.GameInfo = Magic;
	env.Controls = Magic;
	env.ContextPtr = setmetatable({
		IsVisible = function() return true; end, IsHidden = function() return false; end,
		SetUpdate = function(_, f) env.update = f; end, ClearUpdate = function() env.update = nil; end,
	}, { __index = function() return Magic; end });
	env.InstanceManager = { new = function()
		return setmetatable({}, { __index = function(_, k)
			if k == "m_iAllocatedInstances" then return env.alloues; end
			return Magic;
		end });
	end };
	env.PopupDialog = { new = function() return Magic; end };
	env.Input = Magic;
	env.Mouse = Magic;
	env.InputContext = Magic;
	env.PopupPriority = Magic;
	assert(load(Strip(popupVote), "@WorldCongressPopup.lua", "t", env))();
	-- Les données de vote de la première résolution, telles que la fenêtre les lie à ses boutons.
	local UpdateVotingWidget = env.UpdateVotingWidget;
	env.UpdateVotingWidget = function(w, data, ...)
		env.voteA = env.voteA or data;
		return UpdateVotingWidget(w, data, ...);
	end
	env.LuaEvents.WorldCongressPopup_HideWorldCongressBetweenTurns.Add(function() env.hidden = env.hidden + 1; end);
	return env;
end
local function Ops(env) return table.concat(env.ops, " "); end

-- Cache vide à l'ouverture : comportement du jeu (le bloc n'attend plus les résolutions).
local v = NewVoter();
v.alloues = 0;
v.resolutions = { Stage = 1 };
v.SetupWorldCongress(1, true);
Check(Ops(v) == "op:WORLD_CONGRESS_SUBMIT_TURN action:ACTION_ENDTURN" and v.update == nil,
	"cache vide : comportement du jeu (" .. Ops(v) .. ")");

-- Session extraordinaire sans proposition : envoi automatique du jeu.
v = NewVoter();
v.alloues = 0;
v.segment = Hash("TURNSEG_WORLDCONGRESS_2");
v.SetupWorldCongress(2, true);
Check(Ops(v) == "op:WORLD_CONGRESS_SUBMIT_TURN action:ACTION_ENDTURN" and v.update == nil,
	"session extraordinaire sans choix : comportement du jeu (" .. Ops(v) .. ")");

-- Retour au vote : 3 voix à 30 de faveur, envoyées, puis fin de tour annulée.
v = NewVoter();
v.SetupWorldCongress(1, true);
Check(v.voteA ~= nil, "votant : données de vote de la première résolution");
v.voteA.votes = 3;
v.voteA.cost = 30;
v.UpdateWorkingFavor();
Check(v.lookups.LOC_WORLD_CONGRESS_FAVOR_TITLE == 70, "votant : 100 - 30 de faveur avant l'envoi");
v.OnAccept();
Check(Ops(v) == "op:WORLD_CONGRESS_RESOLUTION_VOTE op:WORLD_CONGRESS_SUBMIT_TURN action:ACTION_ENDTURN", "votant : vote envoyé (" .. Ops(v) .. ")");
v.favor = 70;	-- débitée par GameCore
v.Events.LocalPlayerTurnEnd.Fire();
v.Events.LocalPlayerTurnUnready.Fire();
Check(v.hidden == 1, "retour au vote : écran d'attente fermé");
Check(v.voteA.votes == 3, "retour au vote : votes envoyés remis dans la fenêtre");
Check(v.lookups.LOC_WORLD_CONGRESS_FAVOR_TITLE == 70,
	"retour au vote : faveur affichée = celle d'avant l'envoi (" .. tostring(v.lookups.LOC_WORLD_CONGRESS_FAVOR_TITLE) .. ")");
v.ops = {};
v.OnAccept();
Check(Ops(v) == "op:WORLD_CONGRESS_RESOLUTION_VOTE op:WORLD_CONGRESS_SUBMIT_TURN action:ACTION_ENDTURN", "retour au vote : nouvel envoi");
v.Events.LocalPlayerTurnUnready.Fire();
Check(v.hidden == 2, "retour au vote : possible une seconde fois");
v.segment = Hash("TURNSEG_SINGLEPHASE");
v.OnAccept();
v.Events.LocalPlayerTurnUnready.Fire();
Check(v.hidden == 2, "hors du vote : une annulation ne rouvre rien");

-- Retour au vote, tour reparti sans nouvel envoi, puis nouvelle annulation (BGE-61FC66) : les votes
-- envoyés et la faveur à rendre restent ceux du premier envoi.
v = NewVoter();
v.SetupWorldCongress(1, true);
v.voteA.votes = 3;
v.voteA.cost = 30;
v.UpdateWorkingFavor();
v.OnAccept();
v.favor = 70;	-- débitée par GameCore
v.Events.LocalPlayerTurnEnd.Fire();
v.Events.LocalPlayerTurnUnready.Fire();
v.ops = {};
v.Events.LocalPlayerTurnEnd.Fire();	-- fin de tour sans OnAccept
v.voteA = nil;
v.Events.LocalPlayerTurnUnready.Fire();
Check(v.hidden == 2, "seconde annulation sans envoi : écran d'attente fermé");
Check(v.voteA ~= nil and v.voteA.votes == 3, "seconde annulation sans envoi : votes envoyés remis dans la fenêtre");
Check(v.lookups.LOC_WORLD_CONGRESS_FAVOR_TITLE == 70,
	"seconde annulation sans envoi : faveur à rendre gardée (" .. tostring(v.lookups.LOC_WORLD_CONGRESS_FAVOR_TITLE) .. ")");
Check(Ops(v) == "", "seconde annulation sans envoi : rien envoyé (" .. Ops(v) .. ")");

-- Tour du congrès parti sans vote (minuteur de l'exe, BGE-9E21BE), puis fin de tour annulée :
-- la fenêtre se rouvre, votes vides.
v = NewVoter();
v.SetupWorldCongress(1, true);
v.voteA.votes = 2;
v.Events.LocalPlayerTurnEnd.Fire();
v.voteA = nil;
v.Events.LocalPlayerTurnUnready.Fire();
Check(v.hidden == 1, "sans vote envoyé : écran d'attente fermé");
Check(v.voteA ~= nil and v.voteA.votes == 0, "sans vote envoyé : fenêtre repeuplée, votes vides");
local fermes = v.dequeued;
v.Events.WorldCongressStage1.Fire(0);
Check(v.dequeued == fermes, "retour au vote : l'événement de session relancé ne ferme pas la fenêtre");

-- Hors retour au vote, l'événement de session garde le comportement du jeu (fermeture, l'intro ouvre).
v = NewVoter();
fermes = v.dequeued;
v.Events.WorldCongressStage1.Fire(0);
Check(v.dequeued == fermes + 1, "ouverture de session : comportement du jeu");

-- Bouton du congrès pendant le vote, tour actif : la fenêtre est repeuplée avec la session en cours.
v = NewVoter();
v.SetupWorldCongress(1, true);
v.Events.LocalPlayerTurnEnd.Fire();
v.voteA = nil;
v.resolutions = { Stage = 1, [2] = { Type = "WC_RES_Y", FavoredPlayerIDs = {}, DisfavoredPlayerIDs = {}, PossibleTargets = {} } };
v.OnResumeCongress();
Check(v.voteA ~= nil and v.voteA.votes == 0, "bouton du congrès : session en cours repeuplée");
v.turnActive = false;
v.voteA = nil;
v.PopulateLeaderStack = function() end;	-- liste des dirigeants : hors du test
v.OnResumeCongress();
Check(v.voteA == nil, "bouton du congrès, tour fini : comportement du jeu, sans repeuplement");

-- Récapitulatif sur des votes perdus (T74 de BGE-9E21BE) : retour aux résolutions, sans erreur.
v = NewVoter();
v.SetupWorldCongress(1, true);
v.Events.LocalPlayerTurnEnd.Fire();
local okRecap, errRecap = pcall(v.SetPhase, 2);
Check(okRecap, "récapitulatif incomplet : pas d'erreur (" .. tostring(errRecap) .. ")");

-- ---------------------------------------------------------------------------------------------
-- Écran d'attente : bouton de retour au vote (ui_congres_attente.lua).
local ATTENTE_PATH = POPUP_PATH:gsub("WorldCongressPopup%.lua$", "WorldCongressBetweenTurns.lua");
local attente = ReadFile(ATTENTE_PATH) .. "\r\n" .. ReadFile(dir .. "/../../textes/bgd_textes.lua")
	.. ReadFile(dir .. "/../../textes/bgd_texte.lua") .. ReadFile(dir .. "/../src/ui_congres_attente.lua");
local function NewAttente(revote, prepare)
	local env = NewEnv(1, 0);
	env.reseau, env.nuage = true, false;
	env.GameConfiguration.IsNetworkMultiplayer = function() return env.reseau; end
	env.GameConfiguration.IsPlayByCloud = function() return env.nuage; end
	env.connecte, env.mort, env.ia, env.actif = { [0] = true, true, true, true }, {}, {}, { [0] = false, true, true, true };
	env.Network = { IsPlayerConnected = function(id) return env.connecte[id] == true; end };
	-- Joueurs 0 (local) à 3.
	env.Players[3] = { GetID = function() return 3; end };
	env.PlayerConfigurations[3] = env.PlayerConfigurations[2];
	for id = 0, 3 do
		env.Players[id].GetDiplomacy = function() return { HasMet = function() return true; end }; end
		env.Players[id].IsAlive = function() return not env.mort[id]; end
		env.Players[id].IsAI = function() return env.ia[id] == true; end
		env.Players[id].IsTurnActive = function() return env.actif[id]; end
	end
	env.PlayerManager.GetAliveMajors = function()
		local t = {};
		for id = 0, 3 do if not env.mort[id] then table.insert(t, env.Players[id]); end end
		return t;
	end
	env.Civ6RolloverProxy_Revote = function() return revote; end
	env.turnActive = false;
	env.canUnready = true;
	env.elapsed = false;
	env.Players[0].CanUnreadyTurn = function() return env.canUnready; end
	env.UI.IsTurnTimerElapsed = function() return env.elapsed; end
	env.UI.PlaySound = function() end
	env.bouton = { hidden = true };
	function env.bouton:SetHide(h) self.hidden = h; end
	function env.bouton:RegisterCallback(_, f) self.click = f; end
	function env.bouton:SetText(t) self.text = t; end
	function env.bouton:SetToolTipString() end
	env.Controls = setmetatable({ BGD_Revoter = env.bouton }, { __index = function() return Magic; end });
	env.ContextPtr = setmetatable({ IsVisible = function() return true; end }, { __index = function() return Magic; end });
	-- Lignes de la liste, redistribuées dans l'ordre à chaque ouverture comme par le jeu.
	env.lignes, env.prises = {}, 0;
	env.InstanceManager = { new = function()
		return {
			ResetInstances = function() env.prises = 0; end,
			GetInstance = function()
				env.prises = env.prises + 1;
				local ligne = env.lignes[env.prises];
				if ligne == nil then
					ligne = setmetatable({}, mt);
					rawset(ligne, "BG", { SetColor = function(_, c) rawset(ligne, "couleur", c); end });
					rawset(ligne, "Label", { SetText = function(_, t) rawset(ligne, "texte", t); end });
					env.lignes[env.prises] = ligne;
				end
				return ligne;
			end,
		};
	end };
	env.UI.GetColorValue = function(c) return c; end
	rawset(env.Controls, "Status", { SetText = function(_, t) env.statut = t; end });
	env.ferme = 0;
	env.UIManager = setmetatable({ DequeuePopup = function() env.ferme = env.ferme + 1; end }, { __index = function() return Magic; end });
	env.LeaderIcon = Magic;
	env.Mouse = Magic;
	env.PopupPriority = Magic;
	env.Keys = Magic;
	env.KeyEvents = Magic;
	assert(load(Strip(attente), "@WorldCongressBetweenTurns.lua", "t", env))();
	if prepare then prepare(env); end
	function env.Montrer(etape) env.LuaEvents.WorldCongressPopup_ShowWorldCongressBetweenTurns.Fire(etape); end
	env.Montrer(1);
	return env;
end
local att = NewAttente(1);
Check(att.bouton.hidden == false and att.bouton.text == "Revenir au vote", "attente : bouton « Revenir au vote » montré");
att.bouton.click();
Check(Ops(att) == "action:ACTION_UNREADYTURN", "attente : le bouton annule la fin de tour (" .. Ops(att) .. ")");
att.elapsed = true;
att.Events.TurnTimerUpdated.Fire(60, 60);
Check(att.bouton.hidden == true, "attente : caché quand le minuteur est écoulé");
att.elapsed = false;
att.canUnready = false;
att.Events.TurnTimerUpdated.Fire(10, 60);
Check(att.bouton.hidden == true, "attente : caché quand plus personne ne vote");
att.canUnready = true;
att.segment = Hash("TURNSEG_WORLDCONGRESS_RESOLUTION");
att.Events.TurnTimerUpdated.Fire(10, 60);
Check(att.bouton.hidden == true, "attente : caché hors du vote");
Check(NewAttente(0).bouton.hidden == true, "attente : caché sans le détour ou sans POL");

-- Joueurs absents (BGE-843EF6). Lignes 1 à 4 : joueurs 0 à 3, tant que tous sont en vie.
local ETATS = {
	["Absent/COLOR_GREEN"] = "absent",
	["LOC_WORLD_CONGRESS_BETWEEN_TURNS_WAITING/COLOR_DARK_GREY"] = "attente",
	["LOC_WORLD_CONGRESS_BETWEEN_TURNS_SUBMITTED/COLOR_GREEN"] = "envoye",
	["LOC_WORLD_CONGRESS_BETWEEN_TURNS_WAITING"] = "attente",
	["LOC_WORLD_CONGRESS_BETWEEN_TURNS_READY"] = "pret",
};
local function Verifie(env, attendu, quoi)
	local t = {};
	for i = 1, env.prises do
		local cle = tostring(env.lignes[i].texte) .. "/" .. tostring(env.lignes[i].couleur);
		table.insert(t, ETATS[cle] or cle);
	end
	local vu = table.concat(t, " ") .. " > " .. (ETATS[env.statut] or tostring(env.statut));
	Check(vu == attendu and env.ferme == 0, "absents : " .. quoi .. " (" .. vu .. ")");
end
Verifie(NewAttente(1), "envoye attente attente attente > attente", "tous connectés, comme le jeu");
att = NewAttente(1, function(e) e.connecte[1] = false; end);
Verifie(att, "envoye absent attente attente > attente", "non connecté à l'ouverture, les autres encore attendus");
att.Events.RemotePlayerTurnEnd.Fire(2);
Verifie(att, "envoye absent envoye attente > attente", "un connecté a fini, l'autre reste attendu");
att.Events.RemotePlayerTurnEnd.Fire(3);
Verifie(att, "envoye absent envoye envoye > pret", "plus que l'absent : personne d'attendu, écran laissé ouvert");
att.Events.RemotePlayerTurnEnd.Fire(1);
Verifie(att, "envoye absent envoye envoye > pret", "tour de l'absent fini par l'hôte");
att.Events.WorldCongressStage2.Fire(0);
att.Montrer(2);
Verifie(att, "envoye absent attente attente > attente", "étape 2 : les connectés sont attendus de nouveau");
Verifie(NewAttente(1, function(e) e.ia[2] = true; e.connecte[2] = false; end),
	"envoye attente envoye attente > attente", "IA non connectée, comme le jeu");
-- Le dernier : le compte du jeu (ipairs) s'arrête au premier joueur mort, défaut laissé tel quel.
att = NewAttente(1, function(e) e.mort[3] = true; end);
Verifie(att, "envoye attente attente > attente", "éliminé avant l'ouverture : pas dans la liste");
att = NewAttente(1);
att.mort[2] = true;
att.Events.RemotePlayerTurnEnd.Fire(1);
Verifie(att, "envoye envoye absent attente > attente", "éliminé écran ouvert");
att.Montrer(1);
Verifie(att, "envoye envoye attente > attente", "éliminé, écran rouvert : la ligne d'un autre n'est pas touchée");
-- Départ, le joueur étant encore vu connecté, puis retour.
for _, nom in ipairs({ "MultiplayerPrePlayerDisconnected", "MultiplayerPostPlayerDisconnected" }) do
	att = NewAttente(1);
	att.Events[nom].Fire(2);
	Verifie(att, "envoye attente absent attente > attente", "départ pendant l'attente, " .. nom);
	att.Events.RemotePlayerTurnEnd.Fire(1);
	Verifie(att, "envoye envoye absent attente > attente", "le parti reste absent ensuite");
end
att.connecte[2] = false;
att.Events.RemotePlayerTurnEnd.Fire(3);
Verifie(att, "envoye envoye absent envoye > pret", "plus que le parti");
att.Events.MultiplayerPlayerConnected.Fire(2);
Verifie(att, "envoye envoye attente envoye > attente", "retour, tour encore actif : attendu");
att.connecte[2] = true;
att.Events.RemotePlayerTurnEnd.Fire(2);
Verifie(att, "envoye envoye envoye envoye > pret", "le revenu a fini");
att = NewAttente(1, function(e) e.connecte[1] = false; end);
att.actif[1] = false;
att.connecte[1] = true;
att.Events.MultiplayerPlayerConnected.Fire(1);
Verifie(att, "envoye envoye attente attente > attente", "retour, tour déjà fini par l'hôte");
att = NewAttente(1, function(e) e.connecte[1] = false; end);
att.connecte[1] = true;
att.Montrer(1);
Verifie(att, "envoye attente attente attente > attente", "revenu écran fermé : attendu à la réouverture");
att = NewAttente(1);
att.Events.MultiplayerPlayerConnected.Fire(1);
att.Events.RemotePlayerTurnUnready.Fire(1);
Verifie(att, "envoye attente attente attente > attente", "joueur connecté : rien ne change");
for _, cas in ipairs({ { "partie hors réseau", false, false }, { "partie par le cloud", true, true } }) do
	att = NewAttente(1, function(e) e.reseau, e.nuage = cas[2], cas[3]; e.connecte = {}; end);
	att.Events.MultiplayerPostPlayerDisconnected.Fire(1);
	Verifie(att, "envoye attente attente attente > attente", cas[1] .. ", comme le jeu");
end

-- ---------------------------------------------------------------------------------------------
-- Intro du congrès (ui_congres_intro.lua) : relancée par l'annulation de fin de tour d'un autre joueur.
local INTRO_PATH = POPUP_PATH:gsub("WorldCongressPopup%.lua$", "WorldCongressIntro.lua");
local intro = ReadFile(INTRO_PATH) .. "\r\n" .. ReadFile(dir .. "/../src/ui_congres_intro.lua");
local ie = NewEnv(1, 0);
ie.sons = 0;
ie.tour = 100;
ie.Game.GetCurrentGameTurn = function() return ie.tour; end
ie.UI.PlaySound = function(s) if s == "WC_Open" then ie.sons = ie.sons + 1; end end
ie.Controls = Magic;
ie.ContextPtr = Magic;
ie.Input = Magic;
ie.Mouse = Magic;
ie.PopupPriority = Magic;
assert(load(Strip(intro), "@WorldCongressIntro.lua", "t", ie))();
ie.Events.WorldCongressStage1.Fire(0);
Check(ie.sons == 1, "intro : ouverte au début de la session");
ie.Events.WorldCongressStage1.Fire(2);
ie.Events.WorldCongressStage1.Fire(0);
Check(ie.sons == 1, "intro : pas rouverte par une annulation de fin de tour (" .. ie.sons .. ")");
ie.Events.WorldCongressStage2.Fire(0);
Check(ie.sons == 2, "intro : session extraordinaire du même tour ouverte");
ie.tour = 130;
ie.Events.WorldCongressStage1.Fire(0);
Check(ie.sons == 3, "intro : session suivante ouverte");

os.exit(failures == 0 and 0 or 1);
