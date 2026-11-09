package dev.oxkey.autofill

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class HostsTest {
    @Test
    fun anEntryUrlHasItsHost() {
        assertEquals("bank.example", hostOf("https://bank.example/login?x=1"))
        assertEquals("bank.example", hostOf("bank.example"))
        assertEquals("bank.example", hostOf("https://www.Bank.example:8443/"))
        assertEquals("10.0.2.2", hostOf("10.0.2.2"))
        assertNull(hostOf(""))
    }

    @Test
    fun onlyTheSameHostIsExact() {
        assertTrue(sameHost("https://bank.example/login", "bank.example"))
        assertTrue(sameHost("https://www.bank.example", "bank.example"))
        assertFalse("a parent domain entry on a subdomain", sameHost("https://bank.example", "login.bank.example"))
        assertFalse(sameHost("https://evilbank.example", "bank.example"))
        assertFalse(sameHost("", "bank.example"))
    }
}
