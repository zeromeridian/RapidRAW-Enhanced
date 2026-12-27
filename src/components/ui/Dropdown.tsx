import { Fragment, useState, useEffect, useLayoutEffect, useRef, useMemo } from 'react';
import { createPortal } from 'react-dom';
import { AnimatePresence, motion } from 'framer-motion';
import { Check, ChevronDown } from 'lucide-react';
import Input from './Input';
import { MENU_MAX_WIDTH } from './menuWidth';
import Text from './Text';
import { TEXT_COLOR_KEYS, TextColors, TextVariants, TextWeights } from '../../types/typography';
import clsx from 'clsx';

/** Gap between the trigger and the list, and between the list and the window edge. */
const MENU_GAP = 8;

interface MenuPosition {
  left?: number;
  right?: number;
  minWidth: number;
  maxWidth: number;
  top?: number;
  bottom?: number;
  maxHeight: number;
}

/**
 * Below the trigger, or above it when there is more room there, using all the room available. The list is
 * at least as wide as the trigger and grows with its longest option, away from the nearer window edge.
 */
const getMenuPosition = (trigger: DOMRect): MenuPosition => {
  const spaceBelow = window.innerHeight - trigger.bottom - MENU_GAP * 2;
  const spaceAbove = trigger.top - MENU_GAP * 2;
  const placeAbove = spaceAbove > spaceBelow;
  const growsLeft = trigger.left + trigger.right > window.innerWidth;
  const spaceAcross = growsLeft ? trigger.right - MENU_GAP : window.innerWidth - trigger.left - MENU_GAP;
  return {
    ...(growsLeft ? { right: window.innerWidth - trigger.right } : { left: trigger.left }),
    minWidth: trigger.width,
    maxWidth: Math.max(trigger.width, Math.min(MENU_MAX_WIDTH, spaceAcross)),
    ...(placeAbove ? { bottom: window.innerHeight - trigger.top + MENU_GAP } : { top: trigger.bottom + MENU_GAP }),
    maxHeight: Math.max(placeAbove ? spaceAbove : spaceBelow, 0),
  };
};

export interface OptionItem<T extends React.Key> {
  label: string;
  value: T;
  /** A thin line above this option, as the menus' separators (the first of the user's presets after built-ins). */
  dividerAbove?: boolean;
}

interface DropdownProps<T extends React.Key> {
  className?: string;
  onChange: (value: T) => void;
  options: Array<OptionItem<T>>;
  placeholder?: string;
  searchPlaceholder?: string;
  value: T | null;
  disabled?: boolean;
  triggerClassName?: string;
  selectedSuffix?: React.ReactNode;
  /** Long labels (folder paths) wrap onto more lines instead of being cut off. */
  wrapLabels?: boolean;
}

const Dropdown = <T extends React.Key>({
  className = '',
  onChange,
  options,
  placeholder = 'Select an option',
  searchPlaceholder = 'Filter options...',
  value,
  disabled = false,
  triggerClassName = '',
  selectedSuffix,
  wrapLabels = false,
}: DropdownProps<T>) => {
  const labelClassName = wrapLabels ? 'wrap-anywhere' : 'truncate';
  const [isOpen, setIsOpen] = useState(false);
  const dropdownRef = useRef<HTMLDivElement>(null);
  const triggerRef = useRef<HTMLButtonElement>(null);
  const menuRef = useRef<HTMLDivElement>(null);
  const [menuPosition, setMenuPosition] = useState<MenuPosition | null>(null);
  const searchInputRef = useRef<HTMLInputElement>(null);
  const [searchTerm, setSearchTerm] = useState('');
  const [showSearch, setShowSearch] = useState(false);
  const selectedOption = options.find((opt) => opt.value === value) || null;

  useEffect(() => {
    const handleClickOutside = (event: MouseEvent) => {
      const target = event.target as Node;
      // The list is rendered into the document body, so it is outside `dropdownRef`.
      if (dropdownRef.current && !dropdownRef.current.contains(target) && !menuRef.current?.contains(target)) {
        triggerRef.current?.blur();
        setIsOpen(false);
      }
    };
    document.addEventListener('mousedown', handleClickOutside);
    return () => {
      document.removeEventListener('mousedown', handleClickOutside);
    };
  }, []);

  useEffect(() => {
    if (!isOpen) {
      setSearchTerm('');
      setShowSearch(false);
    }
  }, [isOpen]);

  // The list lives outside the panels (which clip their content), so it follows the trigger
  // through scrolling and window resizes.
  useLayoutEffect(() => {
    if (!isOpen) {
      setMenuPosition(null);
      return;
    }
    const update = () => {
      if (triggerRef.current) setMenuPosition(getMenuPosition(triggerRef.current.getBoundingClientRect()));
    };
    const onScroll = (event: Event) => {
      if (!menuRef.current?.contains(event.target as Node)) update();
    };
    update();
    window.addEventListener('resize', update);
    window.addEventListener('scroll', onScroll, true);
    return () => {
      window.removeEventListener('resize', update);
      window.removeEventListener('scroll', onScroll, true);
    };
  }, [isOpen]);

  // Picking lets go of the focus too, so keys such as ratings reach the app, not the search.
  const handleSelect = (option: OptionItem<T>) => {
    onChange(option.value);
    triggerRef.current?.blur();
    setIsOpen(false);
  };

  const filteredOptions = useMemo(() => {
    if (!searchTerm) return options;
    return options.filter((opt) => opt.label.toLowerCase().includes(searchTerm.toLowerCase()));
  }, [options, searchTerm]);

  const isPrintableKey = (e: React.KeyboardEvent<Element>): boolean => {
    if (e.metaKey || e.ctrlKey || e.altKey) return false;
    return e.key.length === 1;
  };

  const handleContainerKeyDown = (e: React.KeyboardEvent) => {
    if (e.key === 'Escape') {
      e.stopPropagation();
      (e.target as HTMLElement).blur();
      setIsOpen(false);
      return;
    }

    if (e.key === 'Enter') {
      if (isOpen && filteredOptions.length === 1) {
        e.stopPropagation();
        e.preventDefault();
        handleSelect(filteredOptions[0]);
      }
      return;
    }

    if (e.target === searchInputRef.current) return;

    if (isPrintableKey(e)) {
      e.stopPropagation();
      e.preventDefault();

      setIsOpen(true);
      setShowSearch(true);
      setSearchTerm((prev) => prev + e.key);
    }
  };

  return (
    <div className={`relative ${className}`} ref={dropdownRef} onKeyDown={handleContainerKeyDown}>
      <button
        ref={triggerRef}
        aria-expanded={isOpen}
        aria-haspopup="listbox"
        disabled={disabled}
        className={clsx(
          'w-full border border-border-color rounded-md px-3 mr-4 py-2 compact:py-1 flex justify-between items-center text-left disabled:opacity-50 disabled:cursor-not-allowed',
          'focus:ring-accent focus:border-accent focus:outline-hidden focus:ring-2',
          triggerClassName || 'bg-surface',
        )}
        // macOS's web view does not focus a clicked button, so typing would not reach the search
        // (upstream `e4415412`); a closed list lets go, so the next key reaches the app (`08798e5b`).
        onClick={(e) => {
          if (isOpen) e.currentTarget.blur();
          else e.currentTarget.focus({ preventScroll: true });
          setIsOpen(!isOpen);
        }}
        type="button"
      >
        <span className="flex min-w-0 items-center gap-1">
          <Text
            as="span"
            variant={TextVariants.label}
            color={TextColors.primary}
            className={clsx(labelClassName, 'compact:text-xs')}
          >
            {selectedOption ? selectedOption.label : placeholder}
          </Text>
          {selectedOption && selectedSuffix}
        </span>
        <ChevronDown
          className={`${TEXT_COLOR_KEYS[TextColors.secondary]} transition-transform duration-200 compact:size-4 ${isOpen ? 'rotate-180' : ''}`}
          size={20}
        />
      </button>

      {createPortal(
        <AnimatePresence>
          {isOpen && menuPosition && (
            <motion.div
              ref={menuRef}
              animate={{ opacity: 1, scale: 1 }}
              className={clsx('fixed z-[60]', menuPosition.bottom === undefined ? 'origin-top' : 'origin-bottom')}
              data-dropdown-menu
              style={{
                left: menuPosition.left,
                right: menuPosition.right,
                minWidth: menuPosition.minWidth,
                maxWidth: menuPosition.maxWidth,
                top: menuPosition.top,
                bottom: menuPosition.bottom,
              }}
              exit={{ opacity: 0, scale: 0.95 }}
              initial={{ opacity: 0, scale: 0.95 }}
              transition={{ duration: 0.1, ease: 'easeOut' }}
            >
              <div
                aria-orientation="vertical"
                className="bg-surface/95 backdrop-blur-md rounded-lg shadow-xl p-2 overflow-y-auto"
                style={{ maxHeight: menuPosition.maxHeight }}
                role="listbox"
              >
                {showSearch && (
                  <Input
                    ref={searchInputRef}
                    value={searchTerm}
                    onChange={(e) => setSearchTerm(e.target.value)}
                    placeholder={searchPlaceholder}
                    autoFocus={true}
                    className="mb-2"
                  />
                )}

                {filteredOptions.map((option: OptionItem<T>, index) => {
                  const isSelected = value === option.value;
                  return (
                    <Fragment key={option.value}>
                      {option.dividerAbove && index > 0 && <div className="h-px bg-text-secondary/20 my-1 mx-2" />}
                      <button
                        onClick={() => handleSelect(option)}
                        className={clsx(
                          'w-full text-left px-3 py-2 rounded-md flex items-center justify-between gap-2',
                          'transition-colors duration-150 hover:bg-bg-primary',
                          {
                            'bg-bg-primary': isSelected,
                          },
                        )}
                        role="option"
                        aria-selected={isSelected}
                      >
                        <Text
                          className={labelClassName}
                          color={TextColors.primary}
                          weight={isSelected ? TextWeights.semibold : TextWeights.normal}
                        >
                          {option.label}
                        </Text>
                        {isSelected && (
                          <Check size={16} className={clsx('shrink-0', TEXT_COLOR_KEYS[TextColors.primary])} />
                        )}
                      </button>
                    </Fragment>
                  );
                })}
              </div>
            </motion.div>
          )}
        </AnimatePresence>,
        document.body,
      )}
    </div>
  );
};

export default Dropdown;
