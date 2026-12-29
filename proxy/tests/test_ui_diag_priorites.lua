-- Test hors jeu de src/ui_diag_priorites.lua : lignes de la file du proxy (src/priorites_diag.rs) annoncées
-- dans le chat, par le vrai ui_depart_chat.lua.
-- Usage : lua5.4 proxy/tests/test_ui_diag_priorites.lua
local dir = arg[0]:match("^(.*)[/\\]") or ".";
local function Lire(nom) local f = assert(io.open(dir .. "/../src/" .. nom, "rb")); local s = f:read("a"); f:close(); return s; end
local BLOC, CHAT = Lire("ui_diag_priorites.lua"), Lire("ui_depart_chat.lua");
local echecs = 0;
local function Check(quoi, ok, vu)
	print((ok and "ok      " or "ÉCHEC   ") .. quoi .. ((not ok and vu ~= nil) and (" : " .. tostring(vu)) or ""));
	if not ok then echecs = echecs + 1; end
end

local function Evenement()
	local f = {};
	return { Add = function(g) f[#f + 1] = g; end, Tirer = function() for _, g in ipairs(f) do g(); end end, n = function() return #f; end };
end

-- cas : { file, chat = false, sansNative, noms = false, chatCasse }
local function Partie(cas)
	local p = { file = cas.file or {}, chat = {}, sorties = {}, lectures = 0, reseau = 0 };
	local recepteurs = {};
	local env = setmetatable({
		Events = { LocalPlayerTurnBegin = Evenement(), GameCoreEventPublishComplete = Evenement() },
		-- Comme le jeu : un événement sans récepteur ne fait rien.
		LuaEvents = { BGD_DepartTexte = setmetatable({ Add = function(f) table.insert(recepteurs, f); end },
			{ __call = function(_, t) for _, f in ipairs(recepteurs) do f(t); end end }) },
		Locale = { Lookup = function(s) return (s:gsub("^LOC_", "")); end },
		PlayerConfigurations = { [0] = { GetPlayerName = function() return "Bob"; end }, [1] = { GetPlayerName = function() return "Alice"; end },
			[2] = { GetPlayerName = function() return "Carla"; end } },
		GameInfo = { Buildings = { [7] = { Name = "LOC_Grande Bibliothèque" } }, GreatPersonIndividuals = { [70] = { Name = "LOC_Hypatie" } } },
		Network = setmetatable({}, { __index = function() p.reseau = p.reseau + 1; return function() end; end }),
		print = function(t) table.insert(p.sorties, tostring(t)); end,
	}, { __index = _G });
	if cas.noms == false then env.PlayerConfigurations = {}; env.GameInfo = {}; end
	if not cas.sansNative then
		env.Civ6RolloverProxy_DiagPriorites = function()
			p.lectures = p.lectures + 1;
			if cas.erreur then error("native"); end
			if #p.file > 0 then return table.remove(p.file, 1); end
		end;
	end
	if cas.chat ~= false then
		local chat = setmetatable({ OnChat = function() end, Controls = {}, m_ChatInstances = {},
			AddChatEntry = function(t) if cas.chatCasse then error("chat"); end table.insert(p.chat, t); end }, { __index = env });
		assert(load(CHAT, "=ui_depart_chat.lua", "t", chat))();
	end
	assert(load(BLOC, "=ui_diag_priorites.lua", "t", env))();
	p.env = env;
	p.publier = env.Events.GameCoreEventPublishComplete.Tirer;
	p.tour = env.Events.LocalPlayerTurnBegin.Tirer;
	return p;
end

local function Ligne(brute, texte, quoi)
	local p = Partie({ file = { brute } });
	p.publier();
	local vu = p.chat[1];
	Check(quoi, #p.chat == 1 and vu == "[COLOR_Civ6Yellow]BGE diag : " .. texte .. "[ENDCOLOR]", vu);
	Check(quoi .. " : aussi dans Lua.log, rien sur le réseau", p.sorties[1] == "BGE diag : " .. texte and p.reseau == 0);
end

Ligne("M;7;1;1;0;0;1:11597,0:3072",
	"merveille disputée (Grande Bibliothèque). Production en excédent : Alice +45,3 ; Bob +12,0. Va à Alice (l'ordre du salon aurait donné Bob).", "deux joueurs");
Ligne("M;7;1;1;1;0;1:11597,0:3072,2:-5120",
	"merveille disputée (Grande Bibliothèque). Production en excédent : Alice +45,3 ; Bob +12,0 ; Carla −20,0. Va à Alice (même résultat que l'ordre du salon).", "trois joueurs, dont un sous le coût, même résultat");
Ligne("M;7;1;0;0;1;0:3072,1:3072",
	"merveille disputée (Grande Bibliothèque). Production en excédent : Bob +12,0 ; Alice +12,0. Va à Bob (égalité, ordre du salon).", "égalité");
Ligne("M;7;1;0;2;1;0:3072,1:3072,2:256",
	"merveille disputée (Grande Bibliothèque). Production en excédent : Bob +12,0 ; Alice +12,0 ; Carla +1,0. Va à Bob (égalité en tête ; l'ordre du salon aurait donné Carla).", "égalité en tête, un autre servi par le jeu");
Ligne("M;7;1;1;?;0;1:3073,0:3072",
	"merveille disputée (Grande Bibliothèque). Production en excédent : Alice +12,004 ; Bob +12,000. Va à Alice (résultat de l'ordre du salon incertain).", "ordre incertain, écart infime montré");
Ligne("M;7;1;1;v;0;1:3072,1:0",
	"merveille disputée (Grande Bibliothèque). Production en excédent : Alice +12,0 ; Alice +0,0. Va à Alice (l'ordre du salon aurait donné une autre de ses villes).", "deux villes du même joueur");
Ligne("M;7;0;1;0;0;1:3072,0:0",
	"merveille disputée (Grande Bibliothèque). Production en excédent : Alice +12,0 ; Bob +0,0. Alice avait la priorité, mais le jeu ne la lui a pas donnée.", "merveille refusée par le jeu");
Ligne("P;70;1;1;0;0;1:38912,0:35968",
	"personnage illustre disputé (Hypatie). Points : Alice 152,0 ; Bob 140,5. Proposé à Alice (l'ordre du salon aurait donné Bob).", "personnage illustre");
Ligne("P;70;1;1;-;0;1:38912,0:35968",
	"personnage illustre disputé (Hypatie). Points : Alice 152,0 ; Bob 140,5. Proposé à Alice (le jeu d'origine ne l'aurait proposé à personne ce tour-ci).", "personnage que le jeu n'aurait proposé à personne");
Ligne("P;70;0;1;0;0;1:38912,0:35968",
	"personnage illustre disputé (Hypatie). Points : Alice 152,0 ; Bob 140,5. Alice avait la priorité, mais le jeu a refusé.", "personnage refusé par le jeu");
Ligne("C;0;0;-1;0;0;1:0,0:-3",
	"victoire culturelle. Marge en touristes : Alice +0 ; Bob −3. Personne ne gagne (l'ordre du salon aurait fait gagner Bob).", "victoire culturelle évitée");
Ligne("C;0;1;1;0;0;1:4,0:2",
	"victoire culturelle. Marge en touristes : Alice +4 ; Bob +2. Va à Alice (l'ordre du salon aurait fait gagner Bob).", "victoire culturelle, autre vainqueur");
Ligne("C;0;1;1;-;0;1:4,0:-20",
	"victoire culturelle. Marge en touristes : Alice +4 ; Bob −20. Va à Alice (le jeu d'origine ne l'aurait constatée qu'au tour suivant).", "victoire culturelle constatée plus tôt");
Ligne("C;0;1;0;0;1;0:4,1:4",
	"victoire culturelle. Marge en touristes : Bob +4 ; Alice +4. Va à Bob (égalité, ordre du salon).", "victoire culturelle, égalité");
Ligne("C;0;0;1;1;0;1:4,0:2",
	"victoire culturelle. Marge en touristes : Alice +4 ; Bob +2. Alice remplit la condition, mais le jeu n'a pas donné la victoire.", "victoire culturelle non donnée");
Ligne("M;99;1;1;9;0;1:256,9:0",
	"merveille disputée (bâtiment n° 99). Production en excédent : Alice +1,0 ; joueur 9 +0,0. Va à Alice (l'ordre du salon aurait donné joueur 9).", "noms inconnus : numéros bruts");

do
	local p = Partie({});
	for _ = 1, 100 do p.publier(); end
	p.tour();
	Check("file vide : une lecture par événement, rien d'affiché", p.lectures == 101 and #p.chat == 0 and #p.sorties == 0);
	-- Début de tour retenu : la ligne attend dans le proxy, l'événement suivant la prend.
	table.insert(p.file, "M;7;1;1;0;0;1:256,0:0");
	table.insert(p.file, "P;70;1;1;0;0;1:512,0:256");
	p.publier();
	Check("arrivées plus tard : les deux, dans l'ordre", #p.chat == 2 and p.chat[1]:find("merveille") and p.chat[2]:find("personnage"));
	p.publier(); p.tour();
	Check("pas affichées deux fois", #p.chat == 2);
	table.insert(p.file, "M;7;1;1;0;0;1:256,0:0");
	p.tour();
	Check("aussi au début du tour local", #p.chat == 3);
	assert(load(BLOC, "=ui_diag_priorites.lua", "t", p.env))();
	Check("bloc ajouté une seule fois", p.env.Events.GameCoreEventPublishComplete.n() == 1);
end
do
	local p = Partie({ file = { "M;7;1;1;0;0;1:256,0:0" }, chat = false });
	Check("sans ChatPanel : pas d'erreur, la ligne est dans Lua.log", pcall(p.publier) and #p.sorties == 1 and p.sorties[1]:find("^BGE diag") ~= nil);
	p = Partie({ file = { "M;7;1;1;0;0;1:256,0:0" }, chatCasse = true });
	Check("chat en échec : erreur contenue", pcall(p.publier) and p.sorties[1]:find("^BGE diag") ~= nil);
	p = Partie({ erreur = true });
	Check("native en échec : erreur contenue", pcall(p.publier) and p.sorties[1]:find("echec") ~= nil);
	p = Partie({ sansNative = true });
	Check("sans la native : aucun abonnement", p.env.Events.GameCoreEventPublishComplete.n() == 0 and #p.sorties == 0);
	p = Partie({ file = { "n'importe quoi", "M;7;1;1;0;0;1:256,0:0" } });
	p.publier();
	Check("ligne illisible montrée telle quelle, la suivante aussi", #p.chat == 2 and p.chat[1]:find("n'importe quoi", 1, true) ~= nil);
	p = Partie({ file = { "P;70;1;1;0;0;1:512,0:256" }, noms = false });
	p.publier();
	Check("sans GameInfo ni joueurs : numéros", p.chat[1]:find("(personnage n° 70). Points : joueur 1 2,0 ; joueur 0 1,0.", 1, true) ~= nil, p.chat[1]);
end

if echecs > 0 then print(echecs .. " échec(s)"); os.exit(1); end
print("diagnostic des priorités : tout est bon");
