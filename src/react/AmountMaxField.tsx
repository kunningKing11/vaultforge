import { TextInput } from "@coinbase/cds-web/controls/TextInput";
import { Box, HStack, VStack } from "@coinbase/cds-web/layout";
import { Text } from "@coinbase/cds-web/typography";

import type { Asset, FiatCurrency } from "../types";
import { MaxAmountButton } from "./MaxAmountButton";
import { swapFiatValue } from "./SwapFiatValue";

/** Shared amount input, Max button, and display-only fiat valuation. */
export function AmountMaxField({
  asset,
  baseUnits,
  currency,
  disabled = false,
  label,
  maxDisabled = false,
  maxLoading = false,
  onChange,
  onMax,
  rate,
  required = false,
  value,
}: {
  asset: Asset | undefined;
  baseUnits: string;
  currency: FiatCurrency;
  disabled?: boolean;
  label: string;
  maxDisabled?: boolean;
  maxLoading?: boolean;
  onChange: (value: string) => void;
  onMax: () => void;
  rate: number;
  required?: boolean;
  value: string;
}) {
  return (
    <VStack gap={1} width="100%">
      <HStack alignItems="stretch" gap={1} width="100%">
        <Box minWidth={0} style={{ flex: "1 1 0" }}>
          <TextInput
            disabled={disabled}
            inputMode="decimal"
            label={label}
            onChange={(event) => onChange(event.target.value)}
            required={required}
            value={value}
            width="100%"
          />
        </Box>
        <Box className="amount-max-control">
          <MaxAmountButton
            disabled={disabled || maxDisabled}
            loading={maxLoading}
            onClick={onMax}
          />
        </Box>
      </HStack>
      <Text color="fgMuted" font="caption" textTransform="none">
        {swapFiatValue(baseUnits, asset, currency, rate)}
      </Text>
    </VStack>
  );
}
