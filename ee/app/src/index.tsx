import { render } from "solid-js/web";
import { App } from "./App";
import { BoardPage } from "./BoardPage";
import { EffortPage } from "./EffortPage";
import { HomePage } from "./HomePage";
import { Overview } from "./Overview";
import { placeOf } from "./place";
import { RecentPage } from "./RecentPage";
import { RepositoryPage } from "./RepositoryPage";
import { SettingsPage } from "./SettingsPage";
import { Commands } from "./shell/Palette";
import "./page.css";

const root = document.getElementById("app");
const place = placeOf(location.pathname);
if (root) {
  const page = () => {
    if (place.kind === "home") return <Overview />;
    if (place.kind === "repositories") return <HomePage />;
    if (place.kind === "board") return <BoardPage />;
    if (place.kind === "recent") return <RecentPage />;
    if (place.kind === "effort") return <EffortPage id={place.id} />;
    if (place.kind === "settings") return <SettingsPage />;
    if (place.kind === "repository") return <RepositoryPage repository={place.repository} />;
    return <App shared={place.kind === "share" ? place.token : undefined} />;
  };
  // The palette and the keys every page shares sit beside whichever page this is.
  render(
    () => (
      <>
        {page()}
        <Commands />
      </>
    ),
    root,
  );
}
