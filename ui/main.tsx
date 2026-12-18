import { loadDevice } from "./lib/devicePreferences";
import { PreferencesProvider } from "./settings/preferences";
import { createRoot } from "react-dom/client";
import "./styles/app.css";
import { App } from "./app/App";
import "@fontsource-variable/inter";

void loadDevice().then(() => {
  createRoot(document.getElementById("root")!).render(
    <PreferencesProvider>
      <App />
    </PreferencesProvider>,
  );
});
