import { Splitter } from "../../components/layout/Splitter";
import { usePersistedNumber } from "../../hooks/usePersistedNumber";
import ItemList from "./ItemList";
import Reader from "./Reader";

const LIST_DEFAULT = 420;

/** Item list and reader side by side, with a resizable divider. */
export default function InboxView() {
  const [listWidth, setListWidth] = usePersistedNumber("scout.listWidth", LIST_DEFAULT, 300, 720);
  return (
    <div className="flex h-full min-w-0">
      <div style={{ width: listWidth }} className="h-full shrink-0">
        <ItemList />
      </div>
      <Splitter label="Resize item list" width={listWidth} onResize={setListWidth} onReset={() => setListWidth(LIST_DEFAULT)} />
      <div className="h-full min-w-0 flex-1">
        <Reader />
      </div>
    </div>
  );
}
