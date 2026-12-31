import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { BrowserRouter, Route, Routes } from "react-router";
import "./index.css";
import AdminLayout from "./components/layout-admin";
import Layout from "./components/layout";
import ArchitecturePage from "./pages/admin/architecture";
import BuildPage from "./pages/admin/build";
import FirmwarePage from "./pages/admin/firmware";
import AdminPage from "./pages/admin/index";
import AdminPackagePage from "./pages/admin/package";
import ProfilePage from "./pages/admin/profile";
import ScreenshotPage from "./pages/admin/screenshot";
import UserPage from "./pages/admin/user";
import VersionPage from "./pages/admin/version";
import ConfirmPage from "./pages/confirm";
import HomePage from "./pages/home";
import LoginPage from "./pages/login";
import LogoutPage from "./pages/logout";
import NotFoundPage from "./pages/not-found";
import PackagePage from "./pages/package";
import PackagesPage from "./pages/packages";
import RegisterPage from "./pages/register";
import ResetPage from "./pages/reset";

// New top-level paths also have to be added to PAGES in server/src/ui.rs
createRoot(document.getElementById("root")).render(
    <StrictMode>
        <BrowserRouter>
            <Routes>
                <Route element={<Layout />}>
                    <Route index element={<HomePage />} />
                    <Route path="packages" element={<PackagesPage />} />
                    <Route path="package/:name" element={<PackagePage />} />
                    <Route path="confirm" element={<ConfirmPage />} />
                    <Route path="login" element={<LoginPage />} />
                    <Route path="logout" element={<LogoutPage />} />
                    <Route path="register" element={<RegisterPage />} />
                    <Route path="reset" element={<ResetPage />} />
                    <Route path="*" element={<NotFoundPage />} />
                </Route>
                <Route path="admin" element={<AdminLayout />}>
                    <Route index element={<AdminPage />} />
                    <Route path="architecture" element={<ArchitecturePage />} />
                    <Route path="build" element={<BuildPage />} />
                    <Route path="firmware" element={<FirmwarePage />} />
                    <Route path="package" element={<AdminPackagePage />} />
                    <Route path="profile" element={<ProfilePage />} />
                    <Route path="screenshot" element={<ScreenshotPage />} />
                    <Route path="user" element={<UserPage />} />
                    <Route path="version" element={<VersionPage />} />
                    <Route path="*" element={<NotFoundPage />} />
                </Route>
            </Routes>
        </BrowserRouter>
    </StrictMode>,
);
