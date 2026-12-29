-- ===========================================================================
-- Civ6RolloverProxy (src/ui_epingles_touches.lua): map pin hotkeys (see map_pins/README.md). With
-- `ui_epingles_touches=on`, the proxy appends it to MapPinManager.lua when that file sets no input
-- handler of its own. Same keys as Detailed Map Tacks:
-- - Shift+A opens the game's map pin popup on the plot under the cursor, or on the local player's
--   pin whose flag is under the mouse, and shows the pins;
-- - Shift+D deletes the local player's pin under the mouse (its flag or its plot), when the pins
--   are shown;
-- - Shift+S hides or shows every pin flag. Local only: nothing is sent.
-- Adding and deleting send the player's configuration once, like the popup and its Delete button.
-- Nothing here runs on PlayerInfoChanged. The input handler stops at the message type for every
-- event but a key release.
-- A mod that includes MapPinManager.lua and then sets its own input handler (DMT, with its own
-- hotkeys) replaces this one. Everything runs under pcall: a failure writes
-- `EpinglesTouches echec <error>` to Lua.log and leaves the host script intact.
-- ===========================================================================
do
local EpinglesTouches_Ok, EpinglesTouches_Err = pcall(function()
	-- The block can run twice in one context (base file included by a mod): install once.
	if EpinglesTouches_Pose then
		return;
	end
	local flags = Controls.MapPinFlags;
	if flags == nil then
		error("MapPinFlags introuvable");
	end
	EpinglesTouches_Pose = true;
	local KEY_UP = KeyEvents.KeyUp;
	local ADD, DELETE, TOGGLE = Keys.A, Keys.D, Keys.S;
	-- InputContext.World. InputContext is a Lua table from Scripts/InputSupport.lua, which
	-- MapPinManager.lua does not include.
	local WORLD = 0x0010;

	-- The local player's pin whose flag is under the mouse. A flag is a UI control drawn above
	-- its plot: the cursor plot is then another plot, and the mouse is not over the world.
	local function HoveredPin(playerID, cfg)
		if flags:IsHidden() or type(GetMapPinFlag) ~= "function" then
			return nil;
		end
		for _, pin in pairs(cfg:GetMapPins()) do
			local flag = GetMapPinFlag(playerID, pin:GetID());
			local button = flag ~= nil and flag.m_Instance ~= nil and flag.m_Instance.NormalButton or nil;
			if button ~= nil and button:HasMouseOver() then
				return pin;
			end
		end
		return nil;
	end

	-- Plot under the cursor, as in DMT: unit flags and city banners above the map do not block it.
	local function CursorPlot()
		local x, y = UI.GetCursorPlotCoord();
		if x == nil or y == nil or Map.GetPlot(x, y) == nil then
			return nil;
		end
		return x, y;
	end

	-- GetMapPin(x, y) creates a pin where there is none: search the existing pins instead.
	local function PinAt(cfg, x, y)
		for _, pin in pairs(cfg:GetMapPins()) do
			if pin:GetHexX() == x and pin:GetHexY() == y then
				return pin;
			end
		end
		return nil;
	end
	local function OnInput(input)
		if input:GetMessageType() ~= KEY_UP then
			return false;
		end
		local key = input:GetKey();
		if key ~= ADD and key ~= DELETE and key ~= TOGGLE then
			return false;
		end
		if not input:IsShiftDown() or input:IsControlDown() or input:IsAltDown()
			or Input.GetActiveContext() ~= WORLD then
			return false;
		end
		if key == TOGGLE then
			flags:SetHide(not flags:IsHidden());
			return true;
		end
		local playerID = Game.GetLocalPlayer();
		local cfg = playerID ~= nil and playerID >= 0 and PlayerConfigurations[playerID] or nil;
		if cfg == nil then
			return false;
		end
		local pin = HoveredPin(playerID, cfg);
		if key == ADD then
			local x, y;
			if pin ~= nil then
				x, y = pin:GetHexX(), pin:GetHexY();
			else
				x, y = CursorPlot();
			end
			if x == nil then
				return false;
			end
			flags:SetHide(false);
			LuaEvents.MapPinPopup_RequestMapPin(x, y);
			return true;
		end
		if flags:IsHidden() then
			return true;
		end
		if pin == nil then
			local x, y = CursorPlot();
			pin = x ~= nil and PinAt(cfg, x, y) or nil;
		end
		if pin ~= nil then
			cfg:DeleteMapPin(pin:GetID());
			Network.BroadcastPlayerInfo();
			UI.PlaySound("Map_Pin_Remove");
		end
		return true;
	end

	-- Placing a pin from the pin list shows the pins again.
	local function OnInterfaceModeChanged()
		if flags:IsHidden() and UI.GetInterfaceMode() == InterfaceModeTypes.PLACE_MAP_PIN then
			flags:SetHide(false);
		end
	end

	ContextPtr:SetInputHandler(OnInput, true);
	Events.InterfaceModeChanged.Add(OnInterfaceModeChanged);
	print("EpinglesTouches\tactif");
end);
if not EpinglesTouches_Ok then
	print("EpinglesTouches\techec\t" .. tostring(EpinglesTouches_Err));
end
end
