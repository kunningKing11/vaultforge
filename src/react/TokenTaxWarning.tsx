import { Button } from "@coinbase/cds-web/buttons";
import { Icon } from "@coinbase/cds-web/icons/Icon";
import { VStack } from "@coinbase/cds-web/layout";
import { Tooltip } from "@coinbase/cds-web/overlays";
import { Text } from "@coinbase/cds-web/typography";

/** Icon-only token-tax warning placed beside a transaction CTA. */
export function TokenTaxWarning({ labels }: { labels: string[] }) {
  if (labels.length === 0) return null;
  return (
    <Tooltip
      content={
        <VStack gap={1} maxWidth="320px">
          <Text font="label2">Token tax</Text>
          {labels.map((label) => (
            <Text font="caption" key={label} textTransform="none">
              {label}
            </Text>
          ))}
        </VStack>
      }
      placement="top"
    >
      <Button
        accessibilityLabel="Token tax warning"
        className="icon-button"
        height="36px"
        minWidth="36px"
        padding={0}
        size="s"
        type="button"
        variant="secondary"
      >
        <Icon color="fgWarning" name="warning" size="s" />
      </Button>
    </Tooltip>
  );
}
