import { loadDevice } from "./lib/devicePreferences";
import { PreferencesProvider } from "./settings/preferences";
import { createRoot } from "react-dom/client";
import "./styles/app.css";
import { App } from "./app/App";
import "@fontsource-variable/red-hat-text";
import "@fontsource-variable/red-hat-display";
import "@fontsource-variable/red-hat-mono";

void loadDevice().then(() => {
  createRoot(document.getElementById("root")!).render(
    <PreferencesProvider>
      <App />
    </PreferencesProvider>,
  );
});
