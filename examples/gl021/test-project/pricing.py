"""Tiny checkout calculator. Prices and results are integer cents."""


def total_cents(unit_cents, quantity, discount_percent=0):
    """Return a discounted total, rounding fractional cents down.

    Negative prices/quantities and discounts outside 0..100 are invalid.
    Inputs are integers; handling other types is outside this exercise.
    """
    subtotal = unit_cents * quantity
    return subtotal - discount_percent
