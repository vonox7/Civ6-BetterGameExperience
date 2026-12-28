-- Test hors jeu de src/ui_depart.lua (départ de tour simultané), sur plusieurs machines simulées
-- qui s'échangent les signaux par un chat simulé :
--   lua proxy/tests/test_ui_depart.lua
local function ReadFile(path)
	local f = assert(io.open(path, "rb"));
	local s = f:read("a");
	f:close();
	return s;
end

local dir = (arg and arg[0] or ""):match("^(.*)[/\\]") or ".";
local BLOC = ReadFile(dir .. "/../../textes/bgd_textes.lua") .. ReadFile(dir .. "/../../textes/bgd_texte.lua") .. ReadFile(dir .. "/../src/ui_depart.lua");

local failures = 0;
local function Check(name, ok)
	print((ok and "ok      " or "ECHEC   ") .. name);
	if not ok then failures = failures + 1; end
end

-- Toutes les machines créées : aucune ne doit avoir journalisé d'erreur (bloc ou gestionnaire).
local MACHINES = {};

local function NewEvent()
	local e = { handlers = {} };
	function e.Add(f) table.insert(e.handlers, f); end
	setmetatable(e, { __call = function(self, ...) for _, f in ipairs(self.handlers) do f(...); end end });
	return e;
end

-- Une partie : joueurs { id = { version, connecte, spectateur, humain } }, une machine par humain
-- connecté qui a le proxy (version non nulle).
local function NewGame(opts)
	local G = { machines = {}, host = opts.host or 0, clock = 0, sent = {}, options = opts };
	G.config = { CPL_SYNCTURN = opts.syncturn, BGD_DEPART_SIMULTANE = opts.option };
	G.players = opts.players;

	function G.Deliver(from, to, text)
		table.insert(G.sent, { from = from, to = to, text = text });
		local m = G.machines[to];
		if m ~= nil and G.players[to].connecte then
			m.Events.MultiplayerChat(from, to, text, 3);
		end
	end

	function G.NewMachine(id)
		local m = { id = id, natives = { attente = false, attendre = 0, partir = 0, joueur = nil }, locaux = {}, update = nil };
		local P = G.players[id];
		-- Événements du jeu seulement : un nom inconnu vaut nil, comme en partie (relevés dans l'UI du jeu).
		local Events = {};
		for _, k in ipairs({ "LocalPlayerTurnBegin", "TurnBegin", "TurnEnd", "GameCoreEventPublishComplete", "LoadScreenClose",
			"MultiplayerChat", "MultiplayerPostPlayerDisconnected", "MultiplayerHostMigrated", "TurnTimerUpdated",
			"ExitToMainMenu", "MultiplayerGameAbandoned" }) do
			Events[k] = NewEvent();
		end
		local LuaEvents = setmetatable({}, { __index = function(t, k)
			local e = NewEvent();
			if k == "BGD_DepartTexte" then e.Add(function(texte) table.insert(m.locaux, texte); end); end
			rawset(t, k, e);
			return e;
		end });
		m.Events = Events;
		local cfg = G.config;
		local env = {
			pcall = pcall, print = function() end, tostring = tostring, tonumber = tonumber, type = type,
			ipairs = ipairs, pairs = pairs, table = table, string = string, math = math, os = { clock = function() return G.clock; end },
			Events = Events, LuaEvents = LuaEvents,
			Locale = { GetCurrentLanguage = function() return { Type = "fr_FR" }; end, Lookup = function(s) return s; end },
			GameConfiguration = {
				GetValue = function(k) return cfg[k]; end,
				SetValue = function(k, v) cfg[k] = v; m.setvalue = (m.setvalue or 0) + 1; end,
				IsNetworkMultiplayer = function() return true; end,
				IsPlayByCloud = function() return false; end,
				IsHotseat = function() return false; end,
				GetMultiplayerPlayerIDs = function()
					local t = {};
					for pid in pairs(G.players) do table.insert(t, pid); end
					table.sort(t);
					return t;
				end,
			},
			PlayerConfigurations = setmetatable({}, { __index = function(_, pid)
				local p = G.players[pid];
				if p == nil then return nil; end
				return {
					IsHuman = function() return p.humain ~= false; end,
					GetLeaderTypeName = function() return p.spectateur and "LEADER_SPECTATOR" or "LEADER_X"; end,
					GetValue = function(_, k) if k == "BGD_VERSION" and p.version then return p.version .. "@h#" .. pid; end end,
					GetPlayerName = function() return "J" .. pid; end,
				};
			end }),
			Players = setmetatable({}, { __index = function(_, pid)
				return { IsAlive = function() return true; end, IsTurnActive = function() return m.tourActif == true; end };
			end }),
			Network = {
				GetLocalPlayerID = function() return id; end,
				IsGameHost = function() return id == G.host; end,
				GetGameHostPlayerID = function() return G.host; end,
				IsPlayerConnected = function(pid) return G.players[pid].connecte; end,
				SendChat = function(text, target, to)
					if target == -1 then
						for pid in pairs(G.machines) do G.Deliver(id, pid, text); end
					else
						G.Deliver(id, to, text);
					end
				end,
			},
			ChatTargetTypes = { CHATTARGET_ALL = -1, CHATTARGET_PLAYER = 3 },
			PlayerOperations = { EXECUTE_SCRIPT = 3735928559 },
			Game = { GetCurrentGameTurn = function() return G.tour; end },
			ContextPtr = {
				SetUpdate = function(_, f) m.update = f; end,
				ClearUpdate = function() m.update = nil; end,
			},
			Civ6RolloverProxy_DepartDispo = function()
				return opts.dispo == false and 0 or 1, opts.minuteur == false and 0 or 1, opts.retenue and 1 or 0;
			end,
			Civ6RolloverProxy_DepartArmer = function(joueur, exec)
				m.natives.arme = true;
				m.natives.armer = (m.natives.armer or 0) + 1;
				m.natives.joueur, m.natives.exec = joueur, exec;
			end,
			Civ6RolloverProxy_FinForcer = function() m.natives.forcer = (m.natives.forcer or 0) + 1; return 1; end,
			Civ6RolloverProxy_FinLever = function() m.natives.lever = (m.natives.lever or 0) + 1; end,
			Civ6RolloverProxy_FinOuvrir = function()
				if m.natives.inconnu then return; end
				m.natives.ouvrir = (m.natives.ouvrir or 0) + 1;
				return 1;
			end,
			Civ6Proxy_ReloadAllTimer = function(tour)  -- reload_all_regle.rs, take_timer
				local note = m.recharge;
				if note == nil or tour <= note then return 0; end
				m.recharge = nil;
				return tour == note + 1 and 1 or 0;
			end,
			Civ6RolloverProxy_DepartSignaux = function() return opts.signaux and 1 or 0; end,
			Civ6RolloverProxy_DepartAttendre = function(joueur, exec)
				m.natives.attente = true;
				m.natives.attendre = m.natives.attendre + 1;
				m.natives.joueur, m.natives.exec = joueur, exec;
			end,
			Civ6RolloverProxy_DepartPartir = function()
				local was = m.natives.attente or m.natives.retenu;
				m.natives.attente = false;
				m.natives.retenu = false;
				m.natives.partir = m.natives.partir + 1;
				return was and 1 or 0;
			end,
			Civ6RolloverProxy_DepartEtat = function()
				return m.natives.attente and 1 or 0, m.natives.rejets or 0, 0, m.natives.retenu and 1 or 0;
			end,
			Civ6RolloverProxy_DepartJournal = function(t) table.insert(m.journal, t); end,
			-- Kept by the proxy, across interfaces of the same machine.
			Civ6RolloverProxy_DepartMemoriser = function(session, masque)
				G.memoire = G.memoire or {};
				G.memoire[id] = { session = session, masque = masque };
			end,
			Civ6RolloverProxy_DepartMemoire = function(session)
				local r = G.memoire and G.memoire[id];
				return (r ~= nil and session ~= "" and r.session == session) and r.masque or 0;
			end,
		};
		m.journal = {};
		-- ContextPtr:ClearUpdate() s'appelle avec « : ».
		env.ContextPtr.ClearUpdate = function() m.update = nil; end;
		local chunk = assert(load(BLOC, "@ui_depart.lua", "t", env));
		chunk();
		m.env = env;
		G.machines[id] = m;
		table.insert(MACHINES, m);

		function m.Charger()
			m.Events.LoadScreenClose();
		end
		function m.Debut()
			m.tourActif = true;
			m.Events.LocalPlayerTurnBegin();
		end
		function m.DebutGlobal()
			m.Events.TurnBegin(G.tour);
		end
		function m.Publie()
			m.Events.GameCoreEventPublishComplete();
		end
		-- Le proxy armé arrête la publication devant le début du tour : ordres retenus, et le Lua
		-- le voit à l'image suivante.
		function m.Retenir()
			if m.natives.arme then
				m.natives.arme = false;
				m.natives.retenu = true;
				m.natives.attente = true;
				m.tourActif = true;
			end
			m.Tic(0);
		end
		-- Départ : la publication reprend, le début du tour arrive à l'interface.
		function m.Relacher()
			if not m.natives.retenu and m.tourActif then
				m.Events.LocalPlayerTurnBegin();
				m.Publie();
			end
		end
		function m.Minuteur(ecoule, limite)
			m.Events.TurnTimerUpdated(ecoule, limite);
		end
		function m.Tic(dt)
			if m.update then m.update(dt or 1); end
		end
		return m;
	end

	for pid, p in pairs(G.players) do
		if p.version ~= nil and p.connecte and p.humain ~= false then
			G.NewMachine(pid);
		end
	end
	G.tour = 10;
	return G;
end

local V = "0.2.0";

do
	-- Tous équipés : l'hôte part quand les deux clients sont prêts, eux à réception.
	local G = NewGame({ option = true, syncturn = true, players = {
		[0] = { version = V, connecte = true }, [1] = { version = V, connecte = true }, [2] = { version = V, connecte = true },
	} });
	local h, a, b = G.machines[0], G.machines[1], G.machines[2];
	Check("CPL_SYNCTURN de MPH coupé au chargement", G.config.CPL_SYNCTURN == false);
	for _, m in pairs(G.machines) do m.Charger(); end
	Check("annonce de l'hôte en vert", #G.sent == 3 and G.sent[1].text:find("COLOR_GREEN") ~= nil);
	G.sent = {};
	G.tour = 11;
	h.Debut(); h.Publie();
	Check("hôte en attente, ordres retenus", h.natives.attente and h.natives.joueur == 0 and h.natives.exec == 3735928559);
	a.Debut();
	Check("pas de signal avant que l'interface ait rattrapé", #G.sent == 0);
	a.Publie();
	Check("client prêt : .bgd_pret 11 à l'hôte", #G.sent == 1 and G.sent[1].text == ".bgd_pret 11" and G.sent[1].to == 0);
	Check("pas de départ tant que B n'est pas prêt", h.natives.attente and a.natives.attente);
	b.Debut(); b.Publie();
	Check("départ envoyé à A et B", #G.sent == 4 and G.sent[3].text == ".bgd_depart 11" and G.sent[4].text == ".bgd_depart 11");
	Check("tous partis", not h.natives.attente and not a.natives.attente and not b.natives.attente);
	Check("un seul départ par machine", h.natives.partir == 1 and a.natives.partir == 1 and b.natives.partir == 1);
	h.Publie(); a.Publie();
	Check("rien de plus envoyé ensuite", #G.sent == 4);

	-- Tour suivant : le client finit avant que l'interface de l'hôte ait rattrapé.
	G.sent = {};
	G.tour = 12;
	a.Debut(); a.Publie();
	b.Debut(); b.Publie();
	Check("signaux reçus avant le début de tour de l'hôte", #G.sent == 2 and a.natives.attente);
	h.Debut(); h.Publie();
	Check("l'hôte prêt part aussitôt", not h.natives.attente and not a.natives.attente and not b.natives.attente);
end

do
	-- Option décochée : rien n'est retenu, la synchro de MPH est quand même coupée.
	local G = NewGame({ option = false, syncturn = true, players = {
		[0] = { version = V, connecte = true }, [1] = { version = V, connecte = true },
	} });
	for _, m in pairs(G.machines) do m.Charger(); end
	G.tour = 11;
	G.machines[0].Debut(); G.machines[0].Publie();
	Check("option décochée : pas d'attente", G.machines[0].natives.attendre == 0 and #G.sent == 0);
	Check("option décochée : CPL_SYNCTURN coupé", G.config.CPL_SYNCTURN == false);
end

do
	-- Proxy indisponible (verdict POL faux) : pas d'attente, l'hôte le dit en rouge.
	local G = NewGame({ option = true, dispo = false, players = {
		[0] = { version = V, connecte = true }, [1] = { version = V, connecte = true },
	} });
	for _, m in pairs(G.machines) do m.Charger(); end
	Check("verdict faux : annonce en rouge", G.sent[1] and G.sent[1].text:find("COLOR_RED") ~= nil);
	G.tour = 11;
	G.machines[0].Debut();
	Check("verdict faux : pas d'attente", G.machines[0].natives.attendre == 0);
end

do
	-- Un humain sans BetterGameDLLs (arrivé en cours de partie) n'est pas attendu ; un spectateur non
	-- plus, et il n'attend pas.
	local G = NewGame({ option = true, players = {
		[0] = { version = V, connecte = true }, [1] = { version = nil, connecte = true },
		[2] = { version = V, connecte = true, spectateur = true },
	} });
	for _, m in pairs(G.machines) do m.Charger(); end
	G.sent = {};
	G.tour = 11;
	G.machines[2].Debut(); G.machines[2].Publie();
	Check("spectateur : pas d'attente", G.machines[2].natives.attendre == 0 and #G.sent == 0);
	G.machines[0].Debut(); G.machines[0].Publie();
		Check("sans proxy et spectateur non attendus : l'hôte part seul", not G.machines[0].natives.attente and #G.sent == 0);
end

do
	-- Hôte spectateur (partie du 2026-11-10) : il ne retient rien, mais reçoit les signaux et donne
	-- le départ ; avant, personne ne le donnait et les joueurs attendaient le délai de sécurité.
	local G = NewGame({ option = true, players = {
		[0] = { version = V, connecte = true, spectateur = true },
		[1] = { version = V, connecte = true }, [2] = { version = V, connecte = true },
	} });
	local h, a, b = G.machines[0], G.machines[1], G.machines[2];
	for _, m in pairs(G.machines) do m.Charger(); end
	G.sent = {};
	G.tour = 2;
	h.DebutGlobal();
	Check("hôte spectateur : rien de retenu chez lui", h.natives.attendre == 0 and h.natives.armer == nil);
	a.Debut(); a.Publie();
	Check("hôte spectateur : pas de départ tant que B n'est pas prêt", a.natives.attente and #G.sent == 1);
	b.Debut(); b.Publie();
	Check("hôte spectateur : départ envoyé à A et B", #G.sent == 4 and G.sent[3].text == ".bgd_depart 2" and G.sent[4].text == ".bgd_depart 2");
	Check("hôte spectateur : A et B partis", not a.natives.attente and not b.natives.attente);
	h.Debut(); h.DebutGlobal();
	Check("hôte spectateur : un seul départ par tour", #G.sent == 4);

	-- Tour suivant : les signaux arrivent avant le début du tour chez l'hôte.
	G.sent = {};
	G.tour = 3;
	a.Debut(); a.Publie(); b.Debut(); b.Publie();
	Check("hôte spectateur : signaux reçus avant son début de tour", #G.sent == 2 and a.natives.attente);
	h.DebutGlobal();
	Check("hôte spectateur : départ dès son début de tour", not a.natives.attente and not b.natives.attente);

	-- Un joueur absent : départ sans lui après le délai.
	G.sent = {};
	G.tour = 4;
	h.DebutGlobal();
	a.Debut(); a.Publie();
	G.clock = G.clock + 61;
	h.Tic(1);
	Check("hôte spectateur : départ sans l'absent après le délai", not a.natives.attente);
end

do
	-- Écran de chargement : le signal attend sa fermeture.
	local G = NewGame({ option = true, players = { [0] = { version = V, connecte = true }, [1] = { version = V, connecte = true } } });
	local h, a = G.machines[0], G.machines[1];
	G.tour = 5;
	h.Debut(); h.Publie(); a.Debut(); a.Publie();
	Check("chargement : en attente, aucun signal", h.natives.attente and a.natives.attente and #G.sent == 0);
	h.Charger();
	Check("hôte chargé : il attend le client", h.natives.attente);
	a.Charger();
	Check("client chargé : départ pour les deux", not h.natives.attente and not a.natives.attente);
end

do
	-- Retardataire : après 60 s, l'hôte part sans lui et le nomme ; le client part en arrivant.
	local G = NewGame({ option = true, players = {
		[0] = { version = V, connecte = true }, [1] = { version = V, connecte = true }, [2] = { version = V, connecte = true },
	} });
	local h, a, b = G.machines[0], G.machines[1], G.machines[2];
	for _, m in pairs(G.machines) do m.Charger(); end
	G.tour = 11;
	h.Debut(); h.Publie(); a.Debut(); a.Publie();
	G.clock = 30; h.Tic();
	Check("30 s : on attend encore B", h.natives.attente and a.natives.attente);
	G.clock = 61; h.Tic();
	Check("61 s : départ sans B", not h.natives.attente and not a.natives.attente);
	local nomme = false;
	for _, t in ipairs(h.locaux) do if t:find("sans J2") then nomme = true; end end
	Check("l'hôte nomme le retardataire", nomme);
	b.Debut(); b.Publie();
	Check("le retardataire, déjà lancé, n'attend pas", not b.natives.attente);
end

do
	-- A player whose BGE never signals (inactive on their side): after two turns started without
	-- them, the host stops waiting; a ready signal makes them waited for again.
	local G = NewGame({ option = true, players = {
		[0] = { version = V, connecte = true }, [1] = { version = V, connecte = true }, [2] = { version = V, connecte = true },
	} });
	local h, a = G.machines[0], G.machines[1];
	G.machines[2] = nil;
	for _, m in pairs(G.machines) do m.Charger(); end
	for tour = 11, 12 do
		G.tour = tour;
		h.Debut(); h.Publie(); a.Debut(); a.Publie();
		G.clock = G.clock + 61; h.Tic();
	end
	Check("never ready: started without them twice", not h.natives.attente and not a.natives.attente);
	local annonce = false;
	for _, t in ipairs(h.locaux) do if t:find("J2") and t:find("attendent plus") then annonce = true; end end
	Check("never ready: the host says it no longer waits", annonce);
	G.tour = 13;
	h.Debut(); h.Publie(); a.Debut(); a.Publie();
	Check("never ready: the next turn starts without waiting", not h.natives.attente and not a.natives.attente);
	h.Events.MultiplayerChat(2, 0, ".bgd_pret 13", 3);
	G.tour = 14;
	h.Debut(); h.Publie(); a.Debut(); a.Publie();
	Check("ready again: waited for again", h.natives.attente and a.natives.attente);
end

do
	-- Leaving the game during a hold: released at once, not by the proxy's safety timer.
	local G = NewGame({ option = true, players = { [0] = { version = V, connecte = true }, [1] = { version = V, connecte = true } } });
	local a = G.machines[1];
	for _, m in pairs(G.machines) do m.Charger(); end
	G.tour = 11;
	a.Debut(); a.Publie();
	Check("hold before leaving", a.natives.attente);
	a.Events.ExitToMainMenu();
	Check("leaving the game releases the hold", not a.natives.attente and a.natives.partir == 1);
end

do
	-- A game configuration wiped mid-game (bad network message) does not turn the start off.
	local G = NewGame({ option = true, players = { [0] = { version = V, connecte = true }, [1] = { version = V, connecte = true } } });
	local a = G.machines[1];
	for _, m in pairs(G.machines) do m.Charger(); end
	G.config.BGD_DEPART_SIMULTANE = nil;
	G.sent = {};
	G.tour = 11;
	a.Debut(); a.Publie();
	Check("configuration wiped: the client still signals ready", #G.sent == 1 and G.sent[1].text == ".bgd_pret 11");
end

do
	-- Un joueur se déconnecte pendant l'attente : il n'est plus attendu.
	local G = NewGame({ option = true, players = { [0] = { version = V, connecte = true }, [1] = { version = V, connecte = true } } });
	local h = G.machines[0];
	for _, m in pairs(G.machines) do m.Charger(); end
	G.tour = 11;
	h.Debut(); h.Publie();
	G.players[1].connecte = false;
	h.Events.MultiplayerPostPlayerDisconnected(1);
	Check("déconnexion : l'hôte part", not h.natives.attente);
end

do
	-- Reconnexion en plein tour : le revenant se déclare prêt, l'hôte lui renvoie le départ.
	local G = NewGame({ option = true, players = { [0] = { version = V, connecte = true }, [1] = { version = V, connecte = false } } });
	local h = G.machines[0];
	h.Charger();
	G.tour = 11;
	h.Debut(); h.Publie();
	Check("seul : l'hôte part aussitôt", not h.natives.attente);
	G.players[1].connecte = true;
	local a = G.NewMachine(1);
	a.tourActif = true;
	a.Charger();
	Check("revenant : départ renvoyé, attente levée", not a.natives.attente and a.natives.partir == 1);
end

do
	-- Signal envoyé par un autre que l'hôte : ignoré.
	local G = NewGame({ option = true, players = { [0] = { version = V, connecte = true }, [1] = { version = V, connecte = true }, [2] = { version = V, connecte = true } } });
	local a = G.machines[1];
	for _, m in pairs(G.machines) do m.Charger(); end
	G.tour = 11;
	a.Debut(); a.Publie();
	a.Events.MultiplayerChat(2, 1, ".bgd_depart 11", 3);
	Check("départ d'un non-hôte ignoré", a.natives.attente);
end

do
	-- Migration d'hôte pendant l'attente : les signaux repartent vers le nouvel hôte.
	local G = NewGame({ option = true, players = { [0] = { version = V, connecte = true }, [1] = { version = V, connecte = true }, [2] = { version = V, connecte = true } } });
	local a, b = G.machines[1], G.machines[2];
	for _, m in pairs(G.machines) do m.Charger(); end
	G.tour = 11;
	a.Debut(); a.Publie(); b.Debut(); b.Publie();
	G.players[0].connecte = false;
	G.machines[0] = nil;
	G.host = 1;
	a.Events.MultiplayerHostMigrated(1);
	b.Events.MultiplayerHostMigrated(1);
	Check("nouvel hôte : départ pour tous", not a.natives.attente and not b.natives.attente);
end

do
	-- Ordres retenus : le joueur est prévenu une fois, puis du départ.
	local G = NewGame({ option = true, players = { [0] = { version = V, connecte = true }, [1] = { version = V, connecte = true } } });
	local h, a = G.machines[0], G.machines[1];
	for _, m in pairs(G.machines) do m.Charger(); end
	G.tour = 11;
	a.Debut(); a.Publie();
	a.natives.rejets = 2; a.Tic();
	a.natives.rejets = 3; a.Tic();
	Check("une seule ligne d'avertissement", #a.locaux == 1 and a.locaux[1]:find("ordres retenus") ~= nil);
	h.Debut(); h.Publie();
	Check("puis « c'est parti »", #a.locaux == 2 and a.locaux[2]:find("parti") ~= nil);
	-- Tour suivant, ordres de nouveau retenus : plus rien d'affiché (une fois par partie).
	G.tour = 12;
	a.Debut(); a.Publie();
	a.natives.rejets = 1; a.Tic();
	h.Debut(); h.Publie();
	Check("tour suivant : pas de nouvel avertissement", #a.locaux == 2);
	Check("tour suivant : départ quand même", not a.natives.attente);
end

-- Début de tour retenu avant l'interface (publication détournée) ---------------------------------
do
	local G = NewGame({ option = true, retenue = true, players = {
		[0] = { version = V, connecte = true }, [1] = { version = V, connecte = true }, [2] = { version = V, connecte = true },
	} });
	local h, a, b = G.machines[0], G.machines[1], G.machines[2];
	for _, m in pairs(G.machines) do m.Charger(); end
	Check("retenue : armé au chargement", h.natives.armer == 1 and a.natives.joueur == 1 and a.natives.exec == 3735928559);
	G.sent = {};
	G.tour = 11;
	for _, m in pairs(G.machines) do m.Events.TurnEnd(); end
	Check("retenue : réarmé à la fin du tour", a.natives.armer == 2 and a.update ~= nil);
	a.Retenir();
	Check("retenue : client prêt dès l'arrêt de la publication", #G.sent == 1 and G.sent[1].text == ".bgd_pret 11");
	Check("retenue : pas d'attente posée par le Lua", a.natives.attendre == 0 and a.natives.retenu);
	h.Retenir();
	Check("retenue : l'hôte attend B", h.natives.retenu and #G.sent == 1);
	b.Retenir();
	Check("retenue : départ envoyé à A et B", #G.sent == 4 and G.sent[3].text == ".bgd_depart 11" and G.sent[4].text == ".bgd_depart 11");
	Check("retenue : publication rendue partout", not h.natives.retenu and not a.natives.retenu and not b.natives.retenu);
	Check("retenue : un seul départ par machine", h.natives.partir == 1 and a.natives.partir == 1 and b.natives.partir == 1);
	for _, m in pairs(G.machines) do m.Relacher(); end
	Check("retenue : le début du tour, arrivé après, ne remet pas en attente",
		h.natives.attendre == 0 and a.natives.attendre == 0 and not a.natives.attente and #G.sent == 4);
	for _, m in pairs(G.machines) do m.Tic(1); end
	Check("retenue : mise à jour coupée une fois tout fini", a.update == nil and h.update == nil);

	-- Tour suivant : un client retenu alors que l'hôte est déjà parti (retardataire) : relâché aussitôt.
	G.tour = 12;
	for _, m in pairs(G.machines) do m.Events.TurnEnd(); end
	h.Retenir(); a.Retenir();
	G.clock = 100; h.Tic(1);
	Check("retenue : l'hôte part sans B après le délai", not h.natives.retenu and not a.natives.retenu);
	b.Retenir();
	Check("retenue : B, déjà lancé, relâché aussitôt", not b.natives.retenu and b.natives.partir == 2);
end

do
	-- Spectateur, ou publication non détournée : pas armé ; l'attente garde l'ancien chemin.
	local G = NewGame({ option = true, retenue = true, players = {
		[0] = { version = V, connecte = true }, [1] = { version = V, connecte = true, spectateur = true },
	} });
	for _, m in pairs(G.machines) do m.Charger(); end
	Check("retenue : spectateur pas armé", G.machines[1].natives.armer == nil and G.machines[0].natives.armer == 1);
	local G2 = NewGame({ option = true, players = { [0] = { version = V, connecte = true }, [1] = { version = V, connecte = true } } });
	for _, m in pairs(G2.machines) do m.Charger(); m.Events.TurnEnd(); end
	Check("sans détour de la publication : pas armé", G2.machines[0].natives.armer == nil);
end

-- Fin simultanée (même option, « No First/Last moves (BGD) ») ------------------------------------
-- `fin` : l'option est cochée (elle donne aussi le départ simultané : les machines attendent).
local function FinGame(opts)
	opts.option = opts.fin;
	opts.players = opts.players or { [0] = { version = V, connecte = true }, [1] = { version = V, connecte = true },
		[2] = { version = V, connecte = true } };
	local G = NewGame(opts);
	for _, m in pairs(G.machines) do m.Charger(); end
	G.sent = {};
	G.tour = 11;
	for _, m in pairs(G.machines) do m.Debut(); end
	return G, G.machines[0], G.machines[1], G.machines[2];
end

local function Envoyes(G, texte)
	local n = 0;
	for _, e in ipairs(G.sent) do if e.text == texte then n = n + 1; end end
	return n;
end

do
	-- Minuteur de l'hôte écoulé : fin envoyée à chacun, tour terminé chez eux.
	local G, h, a, b = FinGame({ fin = true });
	h.Minuteur(10, 60);
	Check("fin : rien avant l'échéance", Envoyes(G, ".bgd_fin 11") == 0);
	h.Minuteur(60, 60);
	Check("fin : .bgd_fin 11 envoyé à A et B", Envoyes(G, ".bgd_fin 11") == 2);
	Check("fin : tour terminé chez A et B", a.natives.forcer == 1 and b.natives.forcer == 1 and h.natives.forcer == nil);
	local ligne = false;
	for _, t in ipairs(a.locaux) do if t:find("minuteur de l'hôte") then ligne = true; end end
	Check("fin : pas de ligne locale sans depart_signaux", not ligne);
	h.Minuteur(61, 60);
	Check("fin : une seule fois par échéance", Envoyes(G, ".bgd_fin 11") == 2);
	-- Nouveau segment (congrès) : minuteur remis à zéro, réarmé.
	h.Minuteur(2, 60); h.Minuteur(60, 60);
	Check("fin : nouveau segment, nouvelle fin", Envoyes(G, ".bgd_fin 11") == 4);
	-- Tour suivant : minuteur rendu à son état, puis mise à jour encore écoulée du tour 11.
	G.sent = {};
	G.tour = 12;
	a.Debut();
	Check("fin : levée au début du tour", a.natives.lever ~= nil and a.natives.lever >= 2);
	h.Debut();
	h.Minuteur(60, 60);
	Check("fin : mise à jour périmée au début du tour ignorée", Envoyes(G, ".bgd_fin 12") == 0);
end

do
	-- Option décochée, ou minuteur de l'exe non détourné : rien n'est envoyé.
	local G, h = FinGame({ fin = false });
	h.Minuteur(10, 60); h.Minuteur(60, 60);
	Check("fin décochée : rien envoyé", #G.sent == 0);
	local G2, h2 = FinGame({ fin = true, minuteur = false });
	h2.Minuteur(10, 60); h2.Minuteur(60, 60);
	Check("fin sans minuteur : rien envoyé", Envoyes(G2, ".bgd_fin 11") == 0);
	local G3, h3 = FinGame({ fin = true });
	h3.Minuteur(0, 0);
	Check("fin sans minuteur de tour : rien envoyé", Envoyes(G3, ".bgd_fin 11") == 0);
end

do
	-- Côté client : signal d'un non-hôte, d'un autre tour, ou tour déjà fini : ignoré.
	local G, h, a, b = FinGame({ fin = true });
	a.Events.MultiplayerChat(2, 1, ".bgd_fin 11", 3);
	Check("fin d'un non-hôte ignorée", a.natives.forcer == nil);
	a.Events.MultiplayerChat(0, 1, ".bgd_fin 10", 3);
	Check("fin d'un autre tour ignorée", a.natives.forcer == nil);
	a.tourActif = false;
	a.Events.MultiplayerChat(0, 1, ".bgd_fin 11", 3);
	Check("fin quand le tour est déjà fini : ignorée", a.natives.forcer == nil);
end

do
	-- Départ donné, puis fin ; avec depart_signaux, la ligne locale de la fin s'affiche.
	local G, h, a = FinGame({ fin = true, signaux = true, players = {
		[0] = { version = V, connecte = true }, [1] = { version = V, connecte = true } } });
	h.Publie(); a.Publie();
	Check("départ puis fin : départ donné", not a.natives.attente);
	h.Minuteur(5, 60); h.Minuteur(60, 60);
	Check("départ puis fin : fin reçue", a.natives.forcer == 1);
	Check("depart_signaux=on : ligne locale de la fin", a.locaux[#a.locaux]:find("minuteur de l'hôte") ~= nil);
end

do
	-- The host stops waiting for a player never ready two turns in a row, and still does not wait
	-- after its interface is reloaded (remap, resync); a ready signal restores the wait.
	local G = NewGame({ option = true, players = {
		[0] = { version = V, connecte = true }, [1] = { version = V, connecte = true }, [2] = { version = V, connecte = true },
	} });
	local h, a = G.machines[0], G.machines[1];
	G.machines[2] = nil;   -- player 2 announces BGE but its turn start is inactive: it never signals
	h.Charger(); a.Charger();
	for tour = 11, 12 do
		G.tour = tour;
		h.Debut(); h.Publie(); a.Debut(); a.Publie();
		G.clock = G.clock + 61; h.Tic(1);
		Check("silent player: turn " .. tour .. " started after the delay", not h.natives.attente);
	end
	G.tour = 13;
	h.Debut(); h.Publie(); a.Debut(); a.Publie();
	Check("silent player: no longer waited for", not h.natives.attente);
	-- The host's interface is reloaded: a new block on the same machine.
	h = G.NewMachine(0);
	h.Charger();
	G.tour = 14;
	h.Debut(); h.Publie(); a.Debut(); a.Publie();
	Check("after a reload of the host: still not waited for", not h.natives.attente);
	-- The player signals ready: waited for again, in this interface and the next.
	h.Events.MultiplayerChat(2, 0, ".bgd_pret 14", 3);
	G.tour = 15;
	h.Debut(); h.Publie(); a.Debut(); a.Publie();
	Check("ready again: waited for", h.natives.attente);
	h = G.NewMachine(0);
	h.Charger();
	G.tour = 16;
	h.Debut(); h.Publie(); a.Debut(); a.Publie();
	Check("ready again, after a reload: waited for", h.natives.attente);
end

do
	-- The host gives no start: the client starts alone after 75 s and says so once; then after 5 s
	-- on the following turns, until the host gives a start again.
	local G = NewGame({ option = true, players = {
		[0] = { version = V, connecte = true }, [1] = { version = V, connecte = true },
	} });
	local h, a = G.machines[0], G.machines[1];
	for _, m in pairs(G.machines) do m.Charger(); end
	G.tour = 11;
	a.Debut(); a.Publie();
	G.clock = 74; a.Tic(1);
	Check("silent host: still waiting at 74 s", a.natives.attente);
	G.clock = 76; a.Tic(1);
	Check("silent host: client starts alone after 75 s", not a.natives.attente and a.natives.partir == 1);
	local lines = #a.locaux;
	Check("silent host: said once", lines >= 1 and a.locaux[lines]:find("75") ~= nil or a.locaux[lines]:find("76") ~= nil);
	G.tour = 12;
	a.Debut(); a.Publie();
	G.clock = 80; a.Tic(1);
	Check("silent host, next turn: still waiting at 4 s", a.natives.attente);
	G.clock = 82; a.Tic(1);
	Check("silent host, next turn: starts after 5 s, nothing more said", not a.natives.attente and #a.locaux == lines);
	-- The host is back: its start restores the full wait.
	G.tour = 13;
	a.Debut(); a.Publie();
	h.Debut(); h.Publie();
	Check("host back: start received", not a.natives.attente);
	G.tour = 14;
	a.Debut(); a.Publie();
	G.clock = 100; a.Tic(1);
	Check("host back: full wait again", a.natives.attente);
	-- The host itself never uses this timer.
	G.tour = 15;
	h.Debut(); h.Publie();
	G.clock = 130; h.Tic(1);
	Check("host: waits for its own delay only", h.natives.attente);
end

do
	-- A lost signal: the client sends its ready signal again every 10 s until the start arrives; a
	-- host that already started answers with the start again (lost start).
	local G = NewGame({ option = true, players = {
		[0] = { version = V, connecte = true }, [1] = { version = V, connecte = true },
	} });
	local h, a = G.machines[0], G.machines[1];
	for _, m in pairs(G.machines) do m.Charger(); end
	G.sent = {};
	G.tour = 11;
	h.Debut(); h.Publie();
	-- Ready signal lost on the way.
	G.players[0].connecte = false;
	a.Debut(); a.Publie();
	G.players[0].connecte = true;
	Check("lost ready: host still waiting", h.natives.attente and a.natives.attente);
	G.clock = 9; a.Tic(1);
	Check("lost ready: nothing sent again before 10 s", #G.sent == 1);
	G.clock = 10; a.Tic(1);
	Check("lost ready: sent again at 10 s, both start", #G.sent == 3 and G.sent[2].text == ".bgd_pret 11"
		and G.sent[3].text == ".bgd_depart 11" and not h.natives.attente and not a.natives.attente);
	G.clock = 30; a.Tic(1);
	Check("lost ready: nothing more once started", #G.sent == 3);

	-- The host's start lost: the next ready signal gets it again.
	G.sent = {};
	G.tour = 12;
	a.Debut(); a.Publie();
	G.players[1].connecte = false;
	h.Debut(); h.Publie();
	G.players[1].connecte = true;
	Check("lost start: host started, client still held", not h.natives.attente and a.natives.attente);
	G.clock = 40; a.Tic(1);
	Check("lost start: ready sent again, start sent again", G.sent[#G.sent].text == ".bgd_depart 12" and not a.natives.attente);
	Check("lost start: host started once", h.natives.partir == 2);
end

do
	-- Held with no ready signal sent (loading screen never closed): the reason is logged once.
	local G = NewGame({ option = true, players = {
		[0] = { version = V, connecte = true }, [1] = { version = V, connecte = true },
	} });
	local a = G.machines[1];
	G.tour = 11;
	a.Debut(); a.Publie();
	G.clock = 11; a.Tic(1);
	G.clock = 12; a.Tic(1);
	local n = 0;
	for _, t in ipairs(a.journal) do
		if t:find("ready not sent after 10 s %(loading screen open") then n = n + 1; end
	end
	Check("ready not sent: reason logged once", n == 1 and #G.sent == 0);
end

do
	-- Simultaneous start inactive on a player: the reason is logged once, nothing is held or sent.
	local function Inactif(opts, motif)
		opts.players = { [0] = { version = V, connecte = true }, [1] = { version = V, connecte = true } };
		local G = NewGame(opts);
		local a = G.machines[1];
		a.Charger();
		for tour = 11, 12 do G.tour = tour; a.Debut(); a.Publie(); end
		local n, ok = 0, false;
		for _, t in ipairs(a.journal) do
			if t:find("simultaneous start inactive %(") then
				n = n + 1;
				ok = t:find(motif, 1, true) ~= nil;
			end
		end
		return n == 1 and ok and not a.natives.attente and #G.sent == 0;
	end
	Check("inactive: proxy unavailable logged once", Inactif({ option = true, dispo = false }, "option checked, proxy available 0"));
	Check("inactive: option unchecked logged once", Inactif({ option = false }, "option unchecked"));
	local G = NewGame({ option = true, players = { [0] = { version = V, connecte = true }, [1] = { version = V, connecte = true } } });
	local a = G.machines[1];
	a.Charger(); G.tour = 11; a.Debut(); a.Publie();
	local vu = false;
	for _, t in ipairs(a.journal) do vu = vu or t:find("simultaneous start inactive", 1, true) ~= nil; end
	Check("active: nothing logged as inactive", not vu);
end

do
	-- ChatPanel.lua suivi de ui_depart_chat.lua : signaux cachés, sauf réglage ; lignes locales.
	local CHAT = ReadFile(dir .. "/../../textes/bgd_textes.lua") .. ReadFile(dir .. "/../../textes/bgd_texte.lua") .. ReadFile(dir .. "/../src/ui_depart_chat.lua");
	local function Panel(signaux)
		local shown, entries = {}, {};
		local LuaEvents = setmetatable({}, { __index = function(t, k) local e = NewEvent(); rawset(t, k, e); return e; end });
		local env = { pcall = pcall, print = function() end, tostring = tostring, type = type, string = string, LuaEvents = LuaEvents,
			Controls = {}, Civ6RolloverProxy_DepartSignaux = function() return signaux; end,
			AddChatEntry = function(texte) table.insert(entries, texte); end };
		env.OnChat = function(from, to, text) table.insert(shown, text); end;
		assert(load(CHAT, "@ui_depart_chat.lua", "t", env))();
		return env, shown, entries, LuaEvents;
	end
	local env, shown, entries, LuaEvents = Panel(0);
	env.OnChat(1, 0, ".bgd_pret 11", 3);
	env.OnChat(1, 0, "bonjour", 3);
	Check("signal caché, message normal affiché", #shown == 1 and shown[1] == "bonjour");
	LuaEvents.BGD_DepartTexte("BGD - x");
	Check("ligne locale ajoutée", #entries == 1);
	local env2, shown2 = Panel(1);
	env2.OnChat(1, 0, ".bgd_depart 11", 3);
	Check("depart_signaux=on : signal affiché", #shown2 == 1);
end

do
	-- ActionPanel.lua suivi de ui_depart_panneau.lua : bouton en attente pendant la retenue.
	local PANNEAU = ReadFile(dir .. "/../src/ui_depart_panneau.lua");
	local retenu, occupe, minuteur, blocages, journal = 0, false, 0, {}, {};
	local UI_JEU = { IsProcessingMessages = function() return occupe; end, GetInterfaceMode = function() return 7; end };
	local debut = NewEvent();
	local env = { pcall = pcall, print = print, tostring = tostring, setmetatable = setmetatable,
		UI = UI_JEU, Events = { LocalPlayerTurnBegin = debut },
		Civ6RolloverProxy_DepartEtat = function() return 1, 0, 0, retenu; end,
		Civ6RolloverProxy_DepartJournal = function(t) table.insert(journal, t); end };
	env.OnTurnTimerUpdated = function() minuteur = minuteur + 1; end;
	env.OnEndTurnBlockingChanged = function(a, b) table.insert(blocages, b); end;
	assert(load(PANNEAU, "@ui_depart_panneau.lua", "t", env))();
	env.OnTurnTimerUpdated(1, 60);
	env.OnEndTurnBlockingChanged(0, 5);
	Check("panneau : hors retenue, état du jeu", env.UI.IsProcessingMessages() == false and minuteur == 1 and #blocages == 1);
	Check("panneau : le reste de UI passe", env.UI.GetInterfaceMode() == 7 and journal[1] == "panneau : posé");
	retenu = 1;
	env.OnTurnTimerUpdated(1, 60);
	env.OnEndTurnBlockingChanged(0, 9);
	Check("panneau : retenue, bouton en attente et jauge figée", env.UI.IsProcessingMessages() == true and minuteur == 1);
	Check("panneau : blocage remis à plus tard", #blocages == 1);
	retenu = 0;
	debut();
	Check("panneau : blocage rejoué au début du tour", #blocages == 2 and blocages[2] == 9);
	debut();
	Check("panneau : rejoué une seule fois", #blocages == 2);
	env.OnTurnTimerUpdated(2, 60);
	Check("panneau : après le départ, tout reprend", env.UI.IsProcessingMessages() == false and minuteur == 2);
	assert(load(PANNEAU, "@ui_depart_panneau.lua", "t", env))();
	env.OnTurnTimerUpdated(3, 60);
	Check("panneau : inclus deux fois, posé une fois", minuteur == 3);
end

-- Minuteur du premier tour après un rechargement de tous (option cochée ou non).
for _, option in ipairs({ true, false }) do
	local nom = "minuteur après rechargement (option " .. tostring(option) .. ") : ";
	local G = NewGame({ option = option, players = {
		[0] = { version = V, connecte = true }, [1] = { version = V, connecte = true }, [2] = { version = V, connecte = true },
	} });
	local h, a, b = G.machines[0], G.machines[1], G.machines[2];
	for _, m in pairs(G.machines) do m.Charger(); end
	local function Demandes()
		local n = 0;
		for _, s in ipairs(G.sent) do if s.text == ".bgd_minuteur " .. G.tour then n = n + 1; end end
		return n;
	end
	G.tour = 45;
	h.DebutGlobal(); h.Debut();
	Check(nom .. "rien sans rechargement", Demandes() == 0 and h.natives.ouvrir == nil);
	h.recharge = 45;
	h.DebutGlobal();
	Check(nom .. "pas au tour du rechargement", Demandes() == 0);
	G.tour = 46;
	a.Debut();
	b.natives.inconnu = true;
	h.DebutGlobal(); h.Debut();
	Check(nom .. "demandé une fois à chaque client", Demandes() == 2);
	Check(nom .. "ouvert chez l'hôte et chez le client déjà en jeu", h.natives.ouvrir == 1 and a.natives.ouvrir == 1);
	Check(nom .. "reçu avant le début du tour, gardé", b.natives.ouvrir == nil);
	a.Minuteur(1, 128); a.Minuteur(2, 128);
	local releves = 0;
	for _, t in ipairs(a.journal) do if t:find("1 s sur 128") or t:find("2 s sur 128") then releves = releves + 1; end end
	Check(nom .. "premier relevé du minuteur journalisé, une fois", releves == 1);
	b.Debut();
	b.natives.inconnu = false;
	b.Publie(); b.Publie(); a.Publie();
	Check(nom .. "nouvel essai quand le minuteur est connu, une seule fois", b.natives.ouvrir == 1 and a.natives.ouvrir == 1);
	a.Events.MultiplayerChat(2, 1, ".bgd_minuteur 46", 3);
	Check(nom .. "ignoré s'il ne vient pas de l'hôte", a.natives.ouvrir == 1);
	a.Events.MultiplayerChat(0, 1, ".bgd_minuteur 45", 3);
	Check(nom .. "ignoré pour un autre tour", a.natives.ouvrir == 1);
	h.recharge = 46;
	h.Events.ExitToMainMenu();
	Check(nom .. "oublié en quittant la partie", h.recharge == nil);
end

do
	-- Fin de tour à annuler, minuteur écoulé (BGE-E92A71).
	local journal, base, reprises = {}, {}, 0;
	local vivant, actif, annulable, ecoule, reponse = true, false, true, true, 1;
	local env = {
		pcall = pcall, tostring = tostring, setmetatable = setmetatable, print = function() end,
		UI = { IsTurnTimerElapsed = function() return ecoule; end },
		Game = { GetLocalPlayer = function() return 0; end, GetCurrentGameTurn = function() return 46; end },
		Players = { [0] = {
			IsAlive = function() return vivant; end, IsTurnActive = function() return actif; end,
			CanUnreadyTurn = function() return annulable; end,
		} },
		DoEndTurn = function(x) table.insert(base, { x, ecoule }); end,
		Civ6RolloverProxy_DepartJournal = function(t) table.insert(journal, t); end,
		Civ6RolloverProxy_FinReprendre = function()
			reprises = reprises + 1;
			if reponse == 1 then ecoule = false; end
			return reponse;
		end,
	};
	assert(load(ReadFile(dir .. "/../src/ui_depart_panneau.lua"), "@ui_depart_panneau.lua", "t", env))();
	env.DoEndTurn(7);
	Check("reprise : minuteur remis à zéro avant DoEndTurn", reprises == 1 and #base == 1 and base[1][1] == 7 and base[1][2] == false);
	env.DoEndTurn();
	Check("reprise : rien si le minuteur n'est pas écoulé", reprises == 1 and #base == 2);
	ecoule, actif = true, true;
	env.DoEndTurn();
	Check("reprise : rien si le tour est encore actif", reprises == 1);
	actif, vivant = false, false;
	env.DoEndTurn();
	Check("reprise : rien pour un joueur mort", reprises == 1);
	vivant, annulable = true, false;
	env.DoEndTurn();
	Check("reprise : rien si le jeu refuse l'annulation, mais journalisé", reprises == 1 and journal[#journal]:find("annulable false") ~= nil);
	ecoule = false;
	env.DoEndTurn();
	Check("reprise : tour non annulable, minuteur pas écoulé : journalisé aussi",
		reprises == 1 and journal[#journal]:find("écoulé false, annulable false") ~= nil);
	ecoule, annulable, reponse = true, true, 0;
	env.DoEndTurn(); env.DoEndTurn();
	local n = 0;
	for _, t in ipairs(journal) do if t:find("reprise 0") then n = n + 1; end end
	Check("reprise : refus du proxy, une seule ligne, DoEndTurn toujours appelé", ecoule and n == 1 and #base == 8);
	env.Civ6RolloverProxy_FinReprendre = function() error("x"); end;
	env.DoEndTurn();
	Check("reprise : une erreur n'empêche pas DoEndTurn", #base == 9 and journal[#journal]:find("erreur") ~= nil);
	env.Civ6RolloverProxy_FinReprendre = nil;
	env.DoEndTurn();
	Check("reprise : sans native, comportement du jeu", #base == 10);
end

do
	local erreurs = {};
	for _, m in ipairs(MACHINES) do
		for _, t in ipairs(m.journal) do
			if t:find("erreur") then table.insert(erreurs, t); end
		end
	end
	Check("aucune erreur journalisée" .. (#erreurs > 0 and (" (" .. erreurs[1] .. ")") or ""), #erreurs == 0);
end

print(failures == 0 and "tout est bon" or (failures .. " échec(s)"));
os.exit(failures == 0 and 0 or 1);
