import { createContext, type ReactNode, useContext, useEffect, useState } from "react";

const storageKey = "vaultforge-hide-portfolio-amounts";
const PortfolioPrivacy = createContext({ hidden: false, toggle: () => {} });

export const hiddenAmount = "••••";

export function PortfolioPrivacyProvider({ children }: { children: ReactNode }) {
  const [hidden, setHidden] = useState(() => {
    try {
      return localStorage.getItem(storageKey) === "true";
    } catch {
      return false;
    }
  });

  useEffect(() => {
    try {
      localStorage.setItem(storageKey, String(hidden));
    } catch {
      // The toggle still works for the current session when storage is unavailable.
    }
  }, [hidden]);

  return (
    <PortfolioPrivacy.Provider value={{ hidden, toggle: () => setHidden((current) => !current) }}>
      {children}
    </PortfolioPrivacy.Provider>
  );
}

export function usePortfolioPrivacy() {
  return useContext(PortfolioPrivacy);
}

export function PortfolioAmount({ children }: { children?: ReactNode }) {
  return usePortfolioPrivacy().hidden ? (
    <span aria-label="Amount hidden" role="img">
      {hiddenAmount}
    </span>
  ) : (
    children
  );
}
