'use client'

import { Checkbox as CheckboxPrimitive } from '@base-ui/react/checkbox'
import { Check } from 'lucide-react'
import { clsx } from 'clsx'
import { twMerge } from 'tailwind-merge'

function cn(...inputs: Parameters<typeof clsx>) {
  return twMerge(clsx(inputs))
}

export function Checkbox({
  className,
  ...props
}: CheckboxPrimitive.Root.Props) {
  return (
    <CheckboxPrimitive.Root
      data-slot="checkbox"
      className={cn(
        'peer flex size-4 shrink-0 cursor-pointer items-center justify-center rounded-[4px] border border-zinc-300 bg-white shadow-2xs transition-colors outline-none',
        'focus-visible:border-zinc-950 focus-visible:ring-2 focus-visible:ring-zinc-950/20',
        'data-[checked]:border-zinc-950 data-[checked]:bg-zinc-950 data-[checked]:text-white',
        'disabled:cursor-not-allowed disabled:opacity-50',
        'dark:border-zinc-700 dark:bg-zinc-950 dark:focus-visible:border-zinc-300 dark:focus-visible:ring-zinc-300/20',
        'dark:data-[checked]:border-white dark:data-[checked]:bg-white dark:data-[checked]:text-zinc-950',
        className,
      )}
      {...props}
    >
      <CheckboxPrimitive.Indicator
        data-slot="checkbox-indicator"
        className="flex items-center justify-center text-current"
      >
        <Check className="size-3 stroke-[2.75]" />
      </CheckboxPrimitive.Indicator>
    </CheckboxPrimitive.Root>
  )
}
