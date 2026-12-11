import { Button } from "@coinbase/cds-web/buttons";
import { TextInput } from "@coinbase/cds-web/controls";
import { HStack, VStack } from "@coinbase/cds-web/layout";
import { Text } from "@coinbase/cds-web/typography";
import { useEffect, useRef, useState } from "react";

import { walletApi } from "../walletApi";

export function ProviderCredentials({
  onDirtyChange,
}: {
  onDirtyChange: (dirty: boolean) => void;
}) {
  const operation = useRef(false);
  const [personalKey, setPersonalKey] = useState<boolean | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState(false);

  useEffect(() => {
    let active = true;
    void walletApi.hasUniswapApiKey().then(
      (configured) => {
        if (active) setPersonalKey(configured);
      },
      () => {
        if (active) setError(true);
      },
    );
    return () => {
      active = false;
    };
  }, []);

  const update = async (value: string | null) => {
    if (operation.current) return;
    operation.current = true;
    setBusy(true);
    setError(false);
    try {
      await walletApi.setUniswapApiKey(value);
      setPersonalKey(value !== null);
    } catch {
      setError(true);
    } finally {
      operation.current = false;
      setBusy(false);
    }
  };

  return (
    <VStack borderedTop gap={1} paddingTop={3} width="100%">
      {personalKey !== null && (
        <Text color="fgMuted" font="body">
          {personalKey ? "Personal Uniswap API key saved" : "No personal Uniswap API key saved"}
        </Text>
      )}
      <form
        onSubmit={(event) => {
          event.preventDefault();
          const form = event.currentTarget;
          const value = new FormData(form).get("uniswap-key");
          form.reset();
          onDirtyChange(false);
          if (typeof value === "string" && value.trim()) void update(value);
        }}
      >
        <VStack gap={1}>
          <TextInput
            autoComplete="off"
            disabled={busy}
            label="Personal Uniswap API key"
            maxLength={512}
            name="uniswap-key"
            onChange={(event) => onDirtyChange(event.target.value.trim() !== "")}
            required
            spellCheck={false}
            type="password"
          />
          <HStack flexWrap="wrap" gap={1}>
            <Button disabled={busy} type="submit" variant="secondary">
              Save API key
            </Button>
            {personalKey && (
              <Button
                disabled={busy}
                onClick={() => void update(null)}
                type="button"
                variant="secondary"
              >
                Remove API key
              </Button>
            )}
          </HStack>
        </VStack>
      </form>
      {error && (
        <Text color="fgNegative" font="body" role="alert">
          Could not access the Uniswap API key in the system credential store.
        </Text>
      )}
    </VStack>
  );
}
