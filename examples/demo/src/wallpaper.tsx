import "./wallpaper.css";

import React, { useEffect, useState } from "react";
import ReactDOM from "react-dom/client";

const LINES = Array.from(
	{
		length: 40,
	},
	(_, i) => `line ${i + 1}`,
);

const App = () => {
	const [clicks, setClicks] = useState(0);
	const [lastKey, setLastKey] = useState("-");

	useEffect(() => {
		const onClick = () => setClicks((n) => n + 1);
		const onKeyDown = (event: KeyboardEvent) => setLastKey(`${event.key} (${event.code})`);
		const onContextMenu = (event: MouseEvent) => event.preventDefault();

		window.addEventListener("click", onClick);
		window.addEventListener("keydown", onKeyDown);
		window.addEventListener("contextmenu", onContextMenu);
		return () => {
			window.removeEventListener("click", onClick);
			window.removeEventListener("keydown", onKeyDown);
			window.removeEventListener("contextmenu", onContextMenu);
		};
	}, []);

	return (
		<>
			<h1>tauri-plugin-wallpaper wallpaper</h1>
			<div id="hover">hover me</div>
			<div id="clicks">clicks: {clicks}</div>
			<div>
				<input
					id="text"
					placeholder="type here"
				/>
				<p id="key">last key: {lastKey}</p>
			</div>
			<div id="scroll">
				{LINES.map((line) => (
					<div key={line}>{line}</div>
				))}
			</div>
		</>
	);
};

const rootElement = document.getElementById("root");

if (!rootElement) {
	throw new Error("Failed to find the root element");
}

ReactDOM.createRoot(rootElement).render(
	<React.StrictMode>
		<App />
	</React.StrictMode>,
);
