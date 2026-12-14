"""Negative controls for the independent writer probes. No PDFs are saved."""
import unittest

from pypdf.generic import (ArrayObject, BooleanObject, DecodedStreamObject, DictionaryObject,
                           NameObject, NumberObject, TextStringObject)

from audit import inspect


def pdf_value(v):
    if isinstance(v, str):
        return NameObject(v) if v.startswith("/") else TextStringObject(v)
    if isinstance(v, bool):
        return BooleanObject(v)
    return NumberObject(v) if isinstance(v, int) else v


def dictionary(**values):
    return DictionaryObject({NameObject("/" + k): pdf_value(v) for k, v in values.items()})


def widget():
    stream = DecodedStreamObject()
    stream[NameObject("/Subtype")] = NameObject("/Form")
    return dictionary(Subtype="/Widget", BS=dictionary(), AP=dictionary(N=stream))


class WriterChecks(unittest.TestCase):
    def test_inherited_omissions(self):
        for probe, kind, key, value in [
            ("TR03", "Tx", "NeedAppearances", False),
            ("TR10", "Tx", "XFA", ArrayObject()),
            ("TR22", "Btn", "AA", dictionary(K=dictionary())),
            ("BT01", "Btn", "V", "/Yes"),
            ("BT10", "Btn", "DA", ""),
            ("BT11", "Btn", "Q", 0),
            ("TX19", "Ch", "RV", ""),
            ("SG01", "Sig", "V", dictionary()),
            ("SG02", "Sig", "DV", dictionary()),
            ("SG04", "Sig", "DS", ""),
            ("WG13", "Tx", "ca", 1),
            ("WG14", "Tx", "C", ArrayObject()),
            ("WG15", "Tx", "PMD", dictionary()),
            ("WG18", "Tx", "F", 64),
            ("WG29", "Tx", "Border", ArrayObject()),
        ]:
            with self.subTest(probe=probe):
                child = widget()
                parent = dictionary(FT="/" + kind, Ff=65536 if kind == "Btn" else 0,
                                    T="field", Kids=ArrayObject([child]))
                form = dictionary(Fields=ArrayObject([parent]))
                self.assertGreater(inspect(form, "2.0")[probe], 0)
                target = form if probe in {"TR03", "TR10"} else child
                target[NameObject("/" + key)] = pdf_value(value)
                with self.assertRaisesRegex(ValueError, probe):
                    inspect(form, "2.0")

    def test_multiple_signature_widgets(self):
        parent = dictionary(FT="/Sig", T="sign", Kids=ArrayObject([widget(), widget()]))
        form = dictionary(Fields=ArrayObject([parent]))
        self.assertEqual(inspect(form, "1.7")["WG20"], 2)
        with self.assertRaisesRegex(ValueError, "SG25"):
            inspect(form, "2.0")

    def test_invalid_appearance_subtype(self):
        child = widget()
        child[NameObject("/FT")] = NameObject("/Tx")
        child["/AP"]["/N"][NameObject("/Subtype")] = NameObject("/Image")
        with self.assertRaisesRegex(ValueError, "WG20"):
            inspect(dictionary(Fields=ArrayObject([child])), "2.0")


if __name__ == "__main__":
    unittest.main()
