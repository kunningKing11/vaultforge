import {
  DefaultSelectEmptyDropdownContents,
  DefaultSelectOption,
} from "@coinbase/cds-web/alpha/select";
import { TextInput } from "@coinbase/cds-web/controls";
import { Box } from "@coinbase/cds-web/layout";
import { useId, useState } from "react";

import { shortAddress } from "../format";
import type { Contact, NetworkId } from "../types";
import { contactAddressForNetwork, contactsForNetwork, looksLikeAddressPrefix } from "./contacts";
import { ScrollArea } from "./ScrollArea";

/**
 * Recipient input that offers matching contact names once the typed value can
 * no longer be an address on the selected network.
 */
export function RecipientField({
  contacts,
  network,
  onChange,
  placeholder,
  value,
}: {
  contacts: readonly Contact[];
  network: NetworkId;
  onChange: (value: string) => void;
  placeholder: string;
  value: string;
}) {
  const [focused, setFocused] = useState(false);
  const [activeId, setActiveId] = useState<string | null>(null);
  const listId = useId();
  const query = value.trim();
  const addressMode = looksLikeAddressPrefix(query, network);
  const matches = addressMode ? [] : contactsForNetwork(contacts, network, query);
  const showList = focused && query.length > 0 && !addressMode;
  const activeIndex = matches.findIndex((contact) => contact.id === activeId);

  function selectContact(contact: Contact) {
    const address = contactAddressForNetwork(contact, network);
    if (!address) return;
    onChange(address);
    setActiveId(null);
    setFocused(false);
  }

  return (
    <Box
      onBlur={(event) => {
        if (!event.currentTarget.contains(event.relatedTarget as Node | null)) {
          setFocused(false);
          setActiveId(null);
        }
      }}
      position="relative"
    >
      <TextInput
        aria-activedescendant={
          showList && activeIndex >= 0 ? `${listId}-${activeIndex}` : undefined
        }
        aria-autocomplete="list"
        aria-controls={showList ? listId : undefined}
        aria-expanded={showList}
        label="Recipient address or contact"
        onChange={(event) => {
          onChange(event.target.value);
          setActiveId(null);
          setFocused(true);
        }}
        onFocus={() => setFocused(true)}
        onKeyDown={(event) => {
          if (!showList) return;
          if (event.key === "Escape") {
            event.preventDefault();
            setFocused(false);
            setActiveId(null);
          } else if ((event.key === "ArrowDown" || event.key === "ArrowUp") && matches.length > 0) {
            event.preventDefault();
            const nextIndex =
              event.key === "ArrowDown"
                ? (activeIndex + 1) % matches.length
                : (activeIndex <= 0 ? matches.length : activeIndex) - 1;
            setActiveId(matches[nextIndex].id);
          } else if (event.key === "Enter" && activeIndex >= 0) {
            event.preventDefault();
            selectContact(matches[activeIndex]);
          }
        }}
        placeholder={placeholder}
        required
        role="combobox"
        value={value}
        width="100%"
      />
      {showList && (
        <Box
          background="bg"
          bordered
          borderRadius={400}
          elevation={2}
          overflow="hidden"
          position="absolute"
          style={{ zIndex: 4 }}
          top="calc(100% + var(--space-0_5))"
          width="100%"
        >
          <ScrollArea
            label="Scroll matching contacts vertically"
            maxHeight={252}
            scrollbarPlacement="inset"
            scrollProps={{
              "aria-label": "Matching contacts",
              id: listId,
              role: "listbox",
            }}
          >
            {matches.length === 0 ? (
              <DefaultSelectEmptyDropdownContents label="No contacts found." />
            ) : (
              matches.map((contact, index) => {
                const address = contactAddressForNetwork(contact, network);
                if (!address) return null;
                return (
                  <DefaultSelectOption
                    description={shortAddress(address)}
                    id={`${listId}-${index}`}
                    key={contact.id}
                    label={contact.name}
                    onClick={() => selectContact(contact)}
                    onMouseDown={(event) => event.preventDefault()}
                    selected={index === activeIndex}
                    tabIndex={-1}
                    type="single"
                    value={contact.id}
                  />
                );
              })
            )}
          </ScrollArea>
        </Box>
      )}
    </Box>
  );
}
