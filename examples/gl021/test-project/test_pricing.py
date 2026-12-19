import unittest

from pricing import total_cents


class PricingTests(unittest.TestCase):
    def test_no_discount(self):
        self.assertEqual(total_cents(199, 3), 597)

    def test_percentage_discount(self):
        self.assertEqual(total_cents(199, 3, 25), 447)

    def test_fractional_cent_rounds_down(self):
        self.assertEqual(total_cents(101, 1, 50), 50)

    def test_full_discount(self):
        self.assertEqual(total_cents(199, 3, 100), 0)

    def test_zero_quantity(self):
        self.assertEqual(total_cents(199, 0, 25), 0)

    def test_invalid_inputs(self):
        for args in [(-1, 1, 0), (100, -1, 0), (100, 1, -1), (100, 1, 101)]:
            with self.subTest(args=args):
                with self.assertRaises(ValueError):
                    total_cents(*args)


if __name__ == "__main__":
    unittest.main()
