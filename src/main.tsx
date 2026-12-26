import React from "react";
import ReactDOM from "react-dom/client";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import App from "./App";
import { hasGlass } from "@/lib/glass";
import { hideWebMenu } from "@/lib/web-menu";
import "./index.css";

// Queries and mutations call the app's own Rust core, so they must also run
// without a network, and an error is final.
const queryClient = new QueryClient({
  defaultOptions: {
    queries: { networkMode: "always", retry: false },
    mutations: { networkMode: "always" },
  },
});

window.addEventListener("contextmenu", hideWebMenu);

void hasGlass(navigator.userAgentData).then((glass) => {
  document.documentElement.toggleAttribute("data-glass", glass);
});

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <QueryClientProvider client={queryClient}>
      <App />
    </QueryClientProvider>
  </React.StrictMode>,
);
