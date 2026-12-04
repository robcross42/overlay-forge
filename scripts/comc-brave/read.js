import { collectComcInventory } from "../../modules/hockey-cards/src/comcInventoryCapture.mjs";

// Injected only after the user clicks Read on a COMC tab.
globalThis.overlayForgeReadComcInventory = () => collectComcInventory(undefined, true);
