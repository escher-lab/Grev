// A text field with a list of choices under it: autocomplete for descriptions, and the
// account fields. Built to the ARIA combobox pattern, so a screen reader announces the
// list and the choice in focus, and the keyboard does everything.

import { type KeyboardEvent, type ReactNode, type Ref, useId, useRef, useState } from "react";
import { Icon } from "../../components/Icon";
import { WithPath } from "../../components/Words";

/** Room the list needs below its field before it opens upward instead: its own most. */
const LIST_ROOM = 288;

export interface ComboboxProps<Option> {
  /** The field's name for assistive technology. */
  label: string;
  /** The list's name for assistive technology. */
  listLabel: string;
  value: string;
  onType(text: string): void;
  options: readonly Option[];
  optionKey(option: Option): string;
  renderOption(option: Option): ReactNode;
  onChoose(option: Option): void;
  /** Where nothing fits what was typed: a last choice, which makes it. Tab passes it by, so
   * nothing is made by moving on. */
  adding?: { label: string; onAdd(): void } | undefined;
  /** Called when the field loses focus with the list closed, to settle what was typed. */
  onSettle?(): void;
  invalid?: boolean;
  describedBy?: string;
  placeholder?: string;
  inputRef?: Ref<HTMLInputElement>;
}

export function Combobox<Option>(props: ComboboxProps<Option>) {
  const listId = useId();
  const input = useRef<HTMLInputElement | null>(null);
  const [open, setOpenState] = useState(false);
  const [above, setAbove] = useState(false);
  const [active, setActive] = useState(0);
  const adding = props.options.length === 0 && props.value.trim() !== "" ? props.adding : undefined;
  const count = adding ? 1 : props.options.length;
  const showing = open && count > 0;
  const activeIndex = Math.min(active, count - 1);
  const optionId = (index: number) => `${listId}-option-${index}`;

  /** Opens the list below the field, or above it where the space below runs out. */
  function setOpen(next: boolean) {
    if (next && !open && input.current) {
      const field = input.current.getBoundingClientRect();
      const frame = input.current.closest("[data-scroll-root]")?.getBoundingClientRect() ?? {
        top: 0,
        bottom: window.innerHeight,
      };
      const below = frame.bottom - field.bottom;
      setAbove(below < LIST_ROOM && field.top - frame.top > below);
    }
    setOpenState(next);
  }

  function choose(index: number) {
    const option = props.options[index];
    if (option !== undefined) {
      props.onChoose(option);
    } else {
      adding?.onAdd();
    }
    setOpen(false);
  }

  function onKeyDown(event: KeyboardEvent<HTMLInputElement>) {
    switch (event.key) {
      case "ArrowDown":
        event.preventDefault();
        event.stopPropagation();
        if (!showing) {
          setOpen(true);
          setActive(0);
        } else {
          setActive((activeIndex + 1) % count);
        }
        break;
      case "ArrowUp":
        if (showing) {
          event.preventDefault();
          event.stopPropagation();
          setActive((activeIndex - 1 + count) % count);
        }
        break;
      case "Enter":
        if (showing) {
          event.preventDefault();
          event.stopPropagation();
          choose(activeIndex);
        }
        break;
      case "Tab":
        // Tab takes the choice in focus and moves on, as GnuCash's quickfill does.
        if (showing && !adding) {
          choose(activeIndex);
        }
        break;
      case "Escape":
        if (showing) {
          event.preventDefault();
          event.stopPropagation();
          setOpen(false);
        }
        break;
    }
  }

  return (
    <div className="combobox">
      <input
        ref={(element) => {
          input.current = element;
          assignRef(props.inputRef, element);
        }}
        type="text"
        className="cell-input"
        role="combobox"
        aria-label={props.label}
        aria-expanded={showing}
        aria-controls={listId}
        aria-autocomplete="list"
        aria-activedescendant={showing ? optionId(activeIndex) : undefined}
        aria-invalid={props.invalid || undefined}
        aria-describedby={props.describedBy}
        placeholder={props.placeholder}
        autoComplete="off"
        spellCheck={false}
        value={props.value}
        onChange={(event) => {
          props.onType(event.target.value);
          setOpen(true);
          setActive(0);
        }}
        onKeyDown={onKeyDown}
        onBlur={() => {
          setOpen(false);
          props.onSettle?.();
        }}
      />
      <div
        id={listId}
        role="listbox"
        aria-label={props.listLabel}
        className={above ? "combobox-list above" : "combobox-list"}
        hidden={!showing}
      >
        {showing &&
          props.options.map((option, index) => (
            // The keyboard stays in the field and points at the choice in focus with
            // aria-activedescendant, as the combobox pattern asks; so no choice takes focus.
            // biome-ignore lint/a11y/useFocusableInteractive: focus stays in the field.
            <div
              key={props.optionKey(option)}
              id={optionId(index)}
              role="option"
              aria-selected={index === activeIndex}
              // Keep focus in the field: choosing with the mouse must not blur it first.
              onMouseDown={(event) => {
                event.preventDefault();
                choose(index);
              }}
              onMouseMove={() => setActive(index)}
            >
              {props.renderOption(option)}
            </div>
          ))}
        {showing && adding && (
          // biome-ignore lint/a11y/useFocusableInteractive: focus stays in the field.
          <div
            id={optionId(0)}
            role="option"
            aria-selected={true}
            className="combobox-add"
            onMouseDown={(event) => {
              event.preventDefault();
              choose(0);
            }}
          >
            <Icon name="plus" />
            {adding.label}
          </div>
        )}
      </div>
    </div>
  );
}

/** An account offered as a choice: its path, on as many lines as it needs. */
export function PathChoice({ path }: { path: string }) {
  return (
    <span>
      <WithPath text={path} />
    </span>
  );
}

function assignRef<T>(ref: Ref<T> | undefined, value: T | null) {
  if (typeof ref === "function") {
    ref(value);
  } else if (ref) {
    ref.current = value;
  }
}
